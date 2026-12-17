//! Read-only monitor format shared by the RP2040, Linux observer and bench.
//! This interface contains only indications. There is no action or drive value.
use crate::{
    adc_mv, cp_mv, negative_valid, pilot, pp_mv, proximity, pwm_valid, Harness, Pilot, Proximity,
    Side,
};

pub const N: usize = 30;
pub const HEADER: [u8; 3] = [b'B', b'1', 1];
pub const ADC_INVALID: u8 = 1;
pub const INPUT_UNSTABLE: u8 = 2;
pub const SAMPLE_GAP: u8 = 4;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Pins(pub u8);
impl Pins {
    pub fn role(self) -> Option<Side> {
        Side::from_straps(self.0 & 1 != 0, self.0 & 2 != 0)
    }
    pub fn harness(self) -> Option<Harness> {
        Harness::from_keys(self.0 & 4 != 0, self.0 & 8 != 0)
    }
    pub fn locked(self) -> bool {
        self.0 & 16 == 0
    }
    pub fn ready(self) -> bool {
        self.0 & 32 == 0
    }
    pub fn returned(self) -> [bool; 2] {
        [self.0 & 64 == 0, self.0 & 128 == 0]
    }
}
pub fn checksum(bytes: &[u8]) -> u16 {
    let mut crc = 0xffffu16;
    for &b in bytes {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Frame {
    pub pins: Pins,
    pub seq: u32,
    pub ms: u32,
    pub cp_min: u16,
    pub cp_max: u16,
    pub pp: u16,
    pub supply: u16,
    pub period: u16,
    pub high: u16,
    pub pulses: u16,
    pub fault: u8,
}
impl Frame {
    pub fn encode(self) -> [u8; N] {
        let mut raw = [0u8; N];
        raw[..3].copy_from_slice(&HEADER);
        raw[3] = self.pins.0;
        raw[4..8].copy_from_slice(&self.seq.to_le_bytes());
        raw[8..12].copy_from_slice(&self.ms.to_le_bytes());
        for (s, t) in raw[12..26].as_chunks_mut::<2>().0.iter_mut().zip([
            self.cp_min,
            self.cp_max,
            self.pp,
            self.supply,
            self.period,
            self.high,
            self.pulses,
        ]) {
            s.copy_from_slice(&t.to_le_bytes());
        }
        raw[26] = self.fault;
        let crc = checksum(&raw[..28]);
        raw[28..].copy_from_slice(&crc.to_le_bytes());
        raw
    }
    pub fn decode(a: &[u8; N]) -> Option<Self> {
        let half = |i: usize| u16::from_le_bytes([a[i], a[i + 1]]);
        let word = |i: usize| u32::from_le_bytes([a[i], a[i + 1], a[i + 2], a[i + 3]]);
        if a[..3] != HEADER || a[27] != 0 || checksum(&a[..28]) != half(28) {
            return None;
        }
        let r = Self {
            pins: Pins(a[3]),
            seq: word(4),
            ms: word(8),
            cp_min: half(12),
            cp_max: half(14),
            pp: half(16),
            supply: half(18),
            period: half(20),
            high: half(22),
            pulses: half(24),
            fault: a[26],
        };
        if r.cp_min > r.cp_max
            || [r.cp_min, r.cp_max, r.pp, r.supply]
                .iter()
                .any(|v| *v > 4095)
            || r.fault & !7 != 0
        {
            return None;
        }
        Some(r)
    }
}
#[derive(Default)]
pub struct Decoder {
    buf: [u8; N],
    used: usize,
    pub rejects: u32,
}
impl Decoder {
    pub fn push(&mut self, x: u8) -> Option<Frame> {
        self.buf[self.used] = x;
        self.used += 1;
        let mut loss = false;
        while self.used > 0 {
            let n = self.used.min(HEADER.len());
            if self.buf[..n] == HEADER[..n] {
                if self.used < N {
                    break;
                }
                if let Some(r) = Frame::decode(&self.buf) {
                    self.used = 0;
                    return Some(r);
                }
            }
            self.buf.copy_within(1..self.used, 0);
            self.used -= 1;
            loss = true;
        }
        self.rejects = self.rejects.wrapping_add(loss as u32);
        None
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Calibration {
    pub adc_ref_mv: u16,
    pub pilot_bias_mv: u16,
}
impl Calibration {
    pub fn new(adc_ref_mv: u16, pilot_bias_mv: u16) -> Option<Self> {
        if !(3100..=3500).contains(&pilot_bias_mv) || !(3100..=3500).contains(&adc_ref_mv) {
            return None;
        }
        Some(Self {
            adc_ref_mv,
            pilot_bias_mv,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub low_mv: i32,
    pub high_mv: i32,
    pub pp_mv: u32,
    pub supply_mv: u32,
    pub peak: Pilot,
    pub pp_state: Proximity,
}
impl Metrics {
    fn read(f: Frame, c: Calibration) -> Option<Self> {
        let low = cp_mv(f.cp_min, c.adc_ref_mv, c.pilot_bias_mv)?;
        let high = cp_mv(f.cp_max, c.adc_ref_mv, c.pilot_bias_mv)?;
        let pp = pp_mv(f.pp, c.adc_ref_mv)?;
        if !(16..=4079).contains(&f.supply) {
            return None;
        }
        let supply = 2 * adc_mv(f.supply, c.adc_ref_mv) as u32;
        let state = match (f.pins.role(), f.pins.harness()) {
            (Some(s), Some(h)) => proximity(s, h, pp, supply),
            _ => Proximity::Invalid,
        };
        Some(Self {
            low_mv: low,
            high_mv: high,
            pp_mv: pp,
            supply_mv: supply,
            peak: pilot(high),
            pp_state: state,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    Starting,
    TransportGap,
    RoleMismatch,
    InputFault,
    Uncalibrated,
    OutOfRange,
    Supply,
    Harness,
    Feedback,
    WaitingForPilot,
    PilotOnly,
    NoLock,
    NoReady,
    Proximity,
    Timing,
    Observed,
}
#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub state: Reading,
    pub metrics: Option<Metrics>,
}
pub struct Monitor {
    role: Side,
    cal: Option<Calibration>,
    last: Option<Frame>,
    count: u8,
}
impl Monitor {
    pub const fn new(role: Side, c: Option<Calibration>) -> Self {
        Self {
            role,
            cal: c,
            last: None,
            count: 0,
        }
    }
    pub fn reset(&mut self) {
        self.last = None;
        self.count = 0;
    }
    pub fn observe(&mut self, f: Frame) -> Report {
        let mut m = None;
        let state = self.qualify(f, &mut m);
        Report { state, metrics: m }
    }
    fn qualify(&mut self, f: Frame, values: &mut Option<Metrics>) -> Reading {
        let old = self.last.replace(f);
        if f.pins.role() != Some(self.role) {
            self.count = 0;
            return Reading::RoleMismatch;
        }
        if f.fault != 0 {
            self.count = 0;
            return Reading::InputFault;
        }
        if let Some(prev) = old {
            if f.seq != prev.seq.wrapping_add(1)
                || !(20..=200).contains(&f.ms.wrapping_sub(prev.ms))
            {
                self.count = 0;
                return Reading::TransportGap;
            }
            if prev.pins != f.pins {
                self.count = 0
            }
        }
        self.count = self.count.saturating_add(1);
        if self.count < 3 {
            return Reading::Starting;
        }
        let Some(c) = self.cal else {
            return Reading::Uncalibrated;
        };
        let Some(m) = Metrics::read(f, c) else {
            return Reading::OutOfRange;
        };
        *values = Some(m);
        if !(4600..=5400).contains(&m.supply_mv) {
            return Reading::Supply;
        }
        if self.role == Side::Secc && f.pins.returned().contains(&true) {
            return Reading::Feedback;
        }
        let Some(h) = f.pins.harness() else {
            return Reading::Harness;
        };
        if f.pulses == 0 {
            return if (m.high_mv - m.low_mv).abs() <= 250 && m.peak == Pilot::A {
                Reading::PilotOnly
            } else {
                Reading::WaitingForPilot
            };
        }
        if !f.pins.locked() {
            return Reading::NoLock;
        }
        if !f.pins.ready() {
            return Reading::NoReady;
        }
        if self.role == Side::Evcc
            && !matches!(
                (h, m.pp_state),
                (Harness::Ccs1, Proximity::LatchReleased) | (Harness::Ccs2, Proximity::CodeOhms(_))
            )
        {
            return Reading::Proximity;
        }
        if !negative_valid(m.low_mv) || !matches!(m.peak, Pilot::B | Pilot::C) {
            return Reading::OutOfRange;
        }
        if f.pulses < 3 || !pwm_valid(f.period.into(), f.high.into()) {
            return Reading::Timing;
        }
        Reading::Observed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(seq: u32) -> Frame {
        Frame {
            seq,
            ms: seq.wrapping_mul(50),
            pins: Pins(202),
            cp_min: 422,
            cp_max: 3153,
            pp: 1119,
            supply: 3102,
            high: 48,
            period: 1000,
            pulses: 48,
            fault: 0,
        }
    }
    fn cal() -> Option<Calibration> {
        Calibration::new(3300, 3300)
    }
    fn pump(m: &mut Monitor, mut f: Frame) -> Report {
        for s in 0..2 {
            f.seq = s;
            f.ms = s * 50;
            m.observe(f);
        }
        f.seq = 2;
        f.ms = 100;
        m.observe(f)
    }
    #[test]
    fn crc_reference() {
        assert_eq!(checksum(b"123456789"), 0x29b1);
        let f = fixture(301);
        let a = f.encode();
        assert_eq!(Frame::decode(&a), Some(f));
        for k in 0..N * 8 {
            let mut x = a;
            x[k / 8] ^= 1 << (k % 8);
            assert!(Frame::decode(&x).is_none());
        }
    }
    #[test]
    fn decoder_recovers() {
        let x = fixture(2).encode();
        for k in 0..N {
            let mut d = Decoder::default();
            let mut seen = 0;
            for &b in b"\x00BB".iter().chain(&x[..k]).chain(&x).chain(&x) {
                if let Some(r) = d.push(b) {
                    assert_eq!(r, fixture(2));
                    seen += 1
                }
            }
            assert_eq!(seen, 2);
        }
    }
    #[test]
    fn no_reporting_without_calibration() {
        let f = fixture(0);
        let q = pump(&mut Monitor::new(Side::Evcc, None), f);
        assert_eq!(q.state, Reading::Uncalibrated);
        assert!(q.metrics.is_none());
        assert!(Calibration::new(3020, 3300).is_none());
        assert_eq!(
            pump(&mut Monitor::new(Side::Secc, cal()), f).state,
            Reading::RoleMismatch
        );
    }
    #[test]
    fn qualification_and_dropout() {
        let mut m = Monitor::new(Side::Evcc, cal());
        assert_eq!(pump(&mut m, fixture(0)).state, Reading::Observed);
        assert_eq!(m.observe(fixture(4)).state, Reading::TransportGap);
        assert_eq!(m.observe(fixture(5)).state, Reading::Starting);
        for (bit, want) in [
            (8, Reading::Harness),
            (16, Reading::NoLock),
            (32, Reading::NoReady),
            (1, Reading::RoleMismatch),
        ] {
            let mut f = fixture(1);
            f.pins.0 ^= bit;
            assert_eq!(pump(&mut Monitor::new(Side::Evcc, cal()), f).state, want)
        }
        let mut f = fixture(1);
        f.pins = Pins(201);
        assert_eq!(
            pump(&mut Monitor::new(Side::Secc, cal()), f).state,
            Reading::Observed
        );
        f.pins.0 ^= 64;
        assert_eq!(
            pump(&mut Monitor::new(Side::Secc, cal()), f).state,
            Reading::Feedback
        );
    }
    #[test]
    fn wrap_is_not_a_gap() {
        let mut m = Monitor::new(Side::Evcc, cal());
        for s in [u32::MAX - 1, u32::MAX] {
            m.observe(fixture(s));
        }
        assert_eq!(m.observe(fixture(0)).state, Reading::Observed);
    }
    #[test]
    fn invalid_status_holds() {
        for (index, expect) in [
            Reading::InputFault,
            Reading::Timing,
            Reading::Supply,
            Reading::Proximity,
            Reading::OutOfRange,
            Reading::WaitingForPilot,
        ]
        .into_iter()
        .enumerate()
        {
            let mut f = fixture(1);
            match index {
                0 => f.fault = INPUT_UNSTABLE,
                1 => f.high = 80,
                2 => f.supply = 1900,
                3 => f.pp = 2054,
                4 => f.cp_min = 0,
                _ => f.pulses = 0,
            }
            assert_eq!(pump(&mut Monitor::new(Side::Evcc, cal()), f).state, expect);
        }
    }
}
