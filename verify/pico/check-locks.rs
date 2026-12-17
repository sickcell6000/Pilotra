//! Fixed offline, read-only observer qualification study. The C input persists,
//! with a separate synthetic lock indication 30 ms later. Never opens a port.
use pilot_b1_sense::{
    observation::{Calibration, Decoder, Monitor, Reading, INPUT_UNSTABLE, N},
    Harness, Pilot, Proximity, Side,
};
use std::fs;

fn nano(s: &str) -> u64 {
    let (a, b) = s.split_once('.').unwrap();
    assert!(b.len() == 5 && b.ends_with("00"));
    a.parse::<u64>().unwrap() * 1000 + b[..3].parse::<u64>().unwrap()
}
fn main() {
    println!("harness,role,offset_ms,seq,label_ms,first_callback_ns,last_callback_ns,lock_at_start,fault,monitor,peak,accepted,delay_from_c_ns");
    for k in 0..50u32 {
        let dir = format!("reports/lock-{k}");
        let records = fs::read_to_string(format!("{dir}/observations.csv")).unwrap();
        let ticks = fs::read_to_string(format!("{dir}/timestamps.csv")).unwrap();
        let mut lines = records.lines().skip(1);
        let mut times = ticks.lines().skip(1);
        let edge_us = (180 + k) * 1000;
        let change_us = edge_us + 30000;
        for (name, key, pp) in [
            ("Ccs1", Harness::Ccs1, Proximity::LatchReleased),
            ("Ccs2", Harness::Ccs2, Proximity::CodeOhms(1500)),
        ] {
            for (label, side) in [("EVCC", Side::Evcc), ("SECC", Side::Secc)] {
                let id = format!("{name}-{k:02}");
                let raw = fs::read(format!("{dir}/{id}-{label}.bin")).unwrap();
                assert_eq!(raw.len(), 10 * N);
                let mut stream = Decoder::default();
                let mut host = Monitor::new(side, Calibration::new(3300, 3300));
                let mut count = 0;
                let mut last_time = 0;
                let mut unstable = 0;
                let mut locked_frames = 0;
                let mut accepted = false;
                for (i, x) in raw.into_iter().enumerate() {
                    let Some(f) = stream.push(x) else { continue };
                    assert_eq!(i + 1, N * (count as usize + 1));
                    assert_eq!((f.seq, f.ms), (count, 20 + 50 * count));
                    assert_eq!(f.pins.role(), Some(side));
                    assert_eq!(f.pins.harness(), Some(key));
                    assert_eq!(f.pins.returned(), [false; 2]);
                    assert!(f.pins.ready());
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
                    let stamp =
                        format!("{name},{label},{k},{edge_us},{change_us},{count},{},", f.ms);
                    let ns = times.next().unwrap().strip_prefix(&stamp).unwrap();
                    let (first, last) = ns.split_once(',').unwrap();
                    let (first, last) = (nano(first), nano(last));
                    assert!(first > last_time && last > first);
                    last_time = last;
                    let lock = f.pins.locked();
                    let expected = if f.fault != 0 {
                        assert_eq!(f.fault, INPUT_UNSTABLE);
                        assert!(!lock);
                        unstable += 1;
                        Reading::InputFault
                    } else if lock {
                        assert!(last > u64::from(change_us) * 1000);
                        locked_frames += 1;
                        if locked_frames < 3 {
                            Reading::Starting
                        } else {
                            Reading::Observed
                        }
                    } else {
                        assert_eq!(locked_frames, 0);
                        if count < 2 {
                            Reading::Starting
                        } else {
                            Reading::NoLock
                        }
                    };
                    let report = host.observe(f);
                    assert_eq!(report.state, expected, "{id} {label} {count}");
                    let signal = if let Some(m) = report.metrics {
                        assert!(matches!(expected, Reading::NoLock | Reading::Observed));
                        assert!((4998..=5002).contains(&m.supply_mv));
                        assert_eq!(
                            m.pp_state,
                            if side == Side::Evcc {
                                pp
                            } else {
                                Proximity::Invalid
                            }
                        );
                        if lock {
                            assert_eq!(m.peak, Pilot::C);
                        }
                        format!("{:?}", m.peak)
                    } else {
                        assert!(matches!(expected, Reading::Starting | Reading::InputFault));
                        String::new()
                    };
                    let ok = expected == Reading::Observed;
                    assert!(ok || !accepted);
                    let delay = if ok {
                        accepted = true;
                        assert!(lock && f.fault == 0 && locked_frames >= 3);
                        (last - u64::from(edge_us) * 1000).to_string()
                    } else {
                        String::new()
                    };
                    println!("{name},{label},{k},{count},{},{first},{last},{lock},{},{expected:?},{signal},{ok},{delay}",f.ms,f.fault);
                    count += 1;
                }
                assert_eq!((count, stream.rejects), (10, 0));
                assert!(accepted && unstable <= 1);
            }
        }
        assert!(lines.next().is_none() && times.next().is_none());
    }
}
