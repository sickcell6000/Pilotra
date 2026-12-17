#![no_std]
//! Pilot B1 shared bench thresholds. Independent of Linux, UART and GPIO.
//! These filters are for a low-voltage study. They never authorize energy transfer.
pub mod observation;
pub const LABEL: &str = "B1";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Evcc,
    Secc,
}
impl Side {
    pub const fn from_straps(a_high: bool, b_high: bool) -> Option<Self> {
        match (a_high, b_high) {
            (false, true) => Some(Self::Evcc),
            (true, false) => Some(Self::Secc),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harness {
    Ccs1,
    Ccs2,
}
impl Harness {
    // ID lines are pulled up on the board. Only one harness key may return low.
    pub const fn from_keys(a_high: bool, b_high: bool) -> Option<Self> {
        match (a_high, b_high) {
            (false, true) => Some(Self::Ccs1),
            (true, false) => Some(Self::Ccs2),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pilot {
    A,
    B,
    C,
    D,
    Unknown,
}
pub const fn pilot(mv: i32) -> Pilot {
    match mv {
        11000..=13000 => Pilot::A,
        8000..=10000 => Pilot::B,
        5000..=7000 => Pilot::C,
        2000..=4000 => Pilot::D,
        _ => Pilot::Unknown,
    }
}
pub const fn negative_valid(mv: i32) -> bool {
    matches!(mv, -13000..=-11000)
}
pub const fn pwm_valid(period_us: u32, high_us: u32) -> bool {
    // Project screen for the short 5 percent pulse, after the analog edge comparator.
    (period_us >= 970 && period_us <= 1030) && (high_us >= 32 && high_us <= 60)
}
pub const fn adc_mv(code: u16, vref_mv: u16) -> i32 {
    (code as i32 * vref_mv as i32 + 2047) / 4095
}
/// Undo R48=150k, R49=33k, R50=39k. v3_bias and ADC ref need separate calibration.
/// Round once, using signed 64 bit math. A rail or missing calibration is rejected.
pub fn cp_mv(code: u16, vref_mv: u16, v3_bias_mv: u16) -> Option<i32> {
    if !(16..=4079).contains(&code)
        || !(3100..=3500).contains(&vref_mv)
        || !(3100..=3500).contains(&v3_bias_mv)
    {
        return None;
    }
    // 1 + 150/33 + 150/39 = 1343/143
    let x = code as i64 * vref_mv as i64 * 1343 - v3_bias_mv as i64 * 4095 * 650;
    Some(((x + x.signum() * (143 * 4095 / 2)) / (143 * 4095)) as i32)
}
pub fn pp_mv(code: u16, vref_mv: u16) -> Option<u32> {
    if code > 4079 || !(3100..=3500).contains(&vref_mv) {
        return None;
    }
    Some(((code as u64 * vref_mv as u64 * 5 + 6142) / (4095 * 3)) as u32)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proximity {
    Open,
    LatchReleased,
    LatchPressed,
    CodeOhms(u16),
    Invalid,
}
/// EV-side presence hints only. Never a cable ampacity decision. PP_SRC via 330 ohms.
/// The station side has no bias. Never interpret it as an EV-side resistance.
pub fn proximity(side: Side, h: Harness, pp: u32, rail: u32) -> Proximity {
    use Proximity::*;
    if side != Side::Evcc || !(4600..=5400).contains(&rail) || pp > rail + 100 {
        return Invalid;
    }
    let r = (1000 * pp + rail / 2) / rail;
    match h {
        Harness::Ccs1 => match r {
            265..=335 => LatchReleased,
            515..=590 => LatchPressed,
            850..=930 => Open,
            _ => Invalid,
        },
        Harness::Ccs2 => match r {
            200..=265 => CodeOhms(100),
            360..=440 => CodeOhms(220),
            635..=708 => CodeOhms(680),
            785..=852 => CodeOhms(1500),
            960..=1020 => Open,
            _ => Invalid,
        },
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pilot_invalid_regions() {
        for x in [0, 1999, 4010, 4999, 7001, 7950, 10001, 10999, 13001] {
            assert_eq!(pilot(x), Pilot::Unknown)
        }
        assert_eq!(pilot(6000), Pilot::C);
        assert!(negative_valid(-11820));
        assert!(!negative_valid(-10100));
        assert!(!pwm_valid(1000, 0));
        assert!(!pwm_valid(900, 50));
    }
    #[test]
    fn conversion_does_not_saturate() {
        for (code, expected) in [(418, -11835), (2764, 5916), (3153, 8865)] {
            assert!((cp_mv(code, 3300, 3300).unwrap() - expected).abs() < 15);
        }
        assert_eq!(cp_mv(0, 3300, 3300), None);
        assert_eq!(cp_mv(2048, 0, 3300), None);
        assert_eq!(pp_mv(0, 3300), Some(0));
        assert_eq!(pp_mv(u16::MAX, 3300), None);
    }
    #[test]
    fn role_is_independent_of_harness() {
        for v in [false, true] {
            assert_eq!(Side::from_straps(v, v), None);
            assert_eq!(Harness::from_keys(v, v), None);
        }
        assert_eq!(Side::from_straps(false, true), Some(Side::Evcc));
        assert_eq!(Side::from_straps(true, false), Some(Side::Secc));
    }
    #[test]
    fn station_has_no_pp_bias() {
        assert_eq!(
            proximity(Side::Secc, Harness::Ccs1, 1500, 5000),
            Proximity::Invalid
        );
        assert_eq!(
            proximity(Side::Evcc, Harness::Ccs1, 1500, 5000),
            Proximity::LatchReleased
        );
        assert_eq!(
            proximity(Side::Evcc, Harness::Ccs1, 2760, 5000),
            Proximity::LatchPressed
        );
        assert_eq!(
            proximity(Side::Evcc, Harness::Ccs2, 2000, 5000),
            Proximity::CodeOhms(220)
        );
        assert_eq!(
            proximity(Side::Evcc, Harness::Ccs2, 0, 5000),
            Proximity::Invalid
        );
    }
}
