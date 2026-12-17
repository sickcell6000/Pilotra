//! Fixed, passive host-side checks for the 50 rp2040js observation fixtures.
//! Simulator callbacks do not model a full serial line or host scheduling.
use pilot_b1_sense::{
    observation::{Calibration, Decoder, Monitor, Reading, N},
    Harness, Pilot, Proximity, Side,
};
use std::fs;

#[derive(Clone, Copy)]
struct Schedule {
    c_ns: u64,
    b_ns: u64,
}

impl Schedule {
    fn for_offset(offset: u32) -> Self {
        let c_ns = u64::from(180 + offset) * 1_000_000;
        Self {
            c_ns,
            b_ns: c_ns + 150_000_000,
        }
    }

    fn at(self, ns: u64) -> Pilot {
        if (self.c_ns..self.b_ns).contains(&ns) {
            Pilot::C
        } else {
            Pilot::B
        }
    }
}

fn ns(micros: &str) -> u64 {
    let (whole, part) = micros.split_once('.').unwrap();
    assert!(part.len() == 5 && part.ends_with("00"));
    whole.parse::<u64>().unwrap() * 1000 + part[..3].parse::<u64>().unwrap()
}

fn callbacks(line: &str, stamp: &str) -> (u64, u64) {
    let times = line
        .strip_prefix(stamp)
        .expect("fixture identity or time label");
    let (first, last) = times.split_once(',').unwrap();
    let (first, last) = (ns(first), ns(last));
    assert!(last >= first);
    (first, last)
}

fn verify(offset: u32) {
    let schedule = Schedule::for_offset(offset);
    let dir = format!("reports/wait-{offset}");
    let records = fs::read_to_string(format!("{dir}/observations.csv")).unwrap();
    let times = fs::read_to_string(format!("{dir}/timestamps.csv")).unwrap();
    let mut lines = records.lines().skip(1);
    let mut times = times.lines().skip(1);
    for (name, key, pp) in [
        ("Ccs1", Harness::Ccs1, Proximity::LatchReleased),
        ("Ccs2", Harness::Ccs2, Proximity::CodeOhms(1500)),
    ] {
        let id = format!("{name}-{offset:02}");
        for (label, side) in [("EVCC", Side::Evcc), ("SECC", Side::Secc)] {
            let raw = fs::read(format!("{dir}/{id}-{label}.bin")).unwrap();
            assert_eq!(raw.len(), 10 * N);
            let mut stream = Decoder::default();
            let mut host = Monitor::new(side, Calibration::new(3300, 3300));
            let mut count = 0;
            let mut previous = 0;
            let mut phases = Vec::new();
            for (i, x) in raw.into_iter().enumerate() {
                let Some(f) = stream.push(x) else { continue };
                assert_eq!(i + 1, N * (count as usize + 1));
                assert_eq!((f.seq, f.ms), (count, 20 + 50 * count));
                assert_eq!(f.fault, 0);
                assert_eq!(f.pins.role(), Some(side));
                assert_eq!(f.pins.harness(), Some(key));
                assert_eq!(f.pins.returned(), [false; 2]);
                assert!(f.pins.locked() && f.pins.ready());
                assert!((49..=50).contains(&f.pulses));
                let fields = [
                    f.seq,
                    f.ms,
                    f.pins.0.into(),
                    f.cp_min.into(),
                    f.cp_max.into(),
                    f.pp.into(),
                    f.supply.into(),
                    f.period.into(),
                    f.high.into(),
                    f.pulses.into(),
                    f.fault.into(),
                ]
                .map(|v| v.to_string())
                .join(",");
                assert_eq!(
                    lines.next().unwrap(),
                    format!("{id},{label},{fields},0,115207")
                );
                let stamp = format!(
                    "{name},{label},{offset},{},{},{count},{},",
                    schedule.c_ns / 1000,
                    schedule.b_ns / 1000,
                    f.ms
                );
                let (first, last) = callbacks(times.next().unwrap(), &stamp);
                let start = u64::from(f.ms) * 1_000_000;
                assert!(first > previous && first > start);
                previous = last;
                let actual = schedule.at(last);
                let report = host.observe(f);
                let expected = if count < 2 {
                    Reading::Starting
                } else {
                    Reading::Observed
                };
                assert_eq!(report.state, expected, "{id} {label} {count}");
                let values = if let Some(m) = report.metrics {
                    assert_eq!(report.state, Reading::Observed);
                    assert!((4998..=5002).contains(&m.supply_mv));
                    assert_eq!(
                        m.pp_state,
                        if side == Side::Evcc {
                            pp
                        } else {
                            Proximity::Invalid
                        }
                    );
                    if phases.last() != Some(&m.peak) {
                        // Only a new observation is required to agree with the fixture.
                        // A peak over a mixed window can legitimately retain the old state.
                        assert_eq!(m.peak, actual, "early transition in {id} {label} {count}");
                        phases.push(m.peak);
                    }
                    format!(
                        "{:?},{},{},{},{:?},{}",
                        m.peak, m.low_mv, m.high_mv, m.pp_mv, m.pp_state, m.supply_mv
                    )
                } else {
                    assert_eq!(report.state, Reading::Starting);
                    ",,,,,".to_owned()
                };
                println!("{name},{label},{offset},{count},{},{first},{last},{actual:?},{expected:?},{values}",f.ms);
                count += 1;
            }
            assert_eq!((count, stream.rejects), (10, 0));
            assert_eq!(phases, [Pilot::B, Pilot::C, Pilot::B], "{id} {label}");
        }
    }
    assert!(lines.next().is_none() && times.next().is_none());
}

fn main() {
    println!("harness,role,offset_ms,seq,start_label_ms,first_callback_ns,complete_callback_ns,input_at_completion,monitor,observed,cp_low_mv,cp_high_mv,pp_mv,pp_class,supply_mv");
    for offset in 0..50 {
        verify(offset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_edges_are_half_open() {
        for offset in 0..50 {
            let s = Schedule::for_offset(offset);
            assert_eq!(s.at(s.c_ns - 1), Pilot::B);
            assert_eq!(s.at(s.c_ns), Pilot::C);
            assert_eq!(s.at(s.b_ns - 1), Pilot::C);
            assert_eq!(s.at(s.b_ns), Pilot::B);
        }
    }

    #[test]
    fn completion_is_the_last_callback_and_not_the_start_label() {
        let stamp = "Ccs1,EVCC,0,180000,330000,4,220,";
        let (first, last) = callbacks(&format!("{stamp}270239.32000,270243.26400"), stamp);
        assert_eq!(last - first, 3944);
        assert_eq!(last - Schedule::for_offset(0).c_ns, 90_243_264);
    }

    #[test]
    #[should_panic]
    fn reject_mixed_up_timestamps() {
        callbacks(
            "Ccs1,SECC,0,180000,330000,4,220,270239.32000,270243.26400",
            "Ccs1,EVCC,",
        );
    }
}
