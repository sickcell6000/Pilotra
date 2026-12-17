//! Host-only check on the eight deterministic RP2040 simulator recordings.
//! No serial transport, device discovery or real outputs.
use pilot_b1_sense::{
    observation::{Calibration, Decoder, Monitor, Reading, N},
    Harness, Pilot, Proximity, Side,
};
use std::fs;

fn main() {
    let dir = "reports/firmware";
    let table = fs::read_to_string(format!("{dir}/observation.csv")).unwrap();
    let mut lines = table.lines().skip(1);
    println!("case,fixture_role,seq,t_ms,detected_role,detected_harness,monitor,cp_low_mv,cp_high_mv,peak,pp_mv,pp_class,supply_mv");
    for (case, key) in [
        ("Ccs1", Some(Harness::Ccs1)),
        ("Ccs2", Some(Harness::Ccs2)),
        ("Open", None),
        ("Straps", Some(Harness::Ccs1)),
    ] {
        for (label, side) in [("EVCC", Side::Evcc), ("SECC", Side::Secc)] {
            let role = (case != "Straps").then_some(side);
            let path = format!("{dir}/{case}-{label}.bin");
            let raw = fs::read(path).unwrap();
            assert_eq!(raw.len(), 4 * N);
            let mut stream = Decoder::default();
            let mut host = Monitor::new(side, Calibration::new(3300, 3300));
            let mut no_cal = Monitor::new(side, None);
            let mut count = 0;
            for (i, x) in raw.into_iter().enumerate() {
                let Some(f) = stream.push(x) else { continue };
                assert_eq!(i + 1, N * (count as usize + 1));
                assert_eq!((f.seq, f.ms), (count, 20 + 50 * count));
                assert_eq!(f.fault, 0);
                assert_eq!(f.pins.role(), role);
                assert_eq!(f.pins.harness(), key);
                assert_eq!(f.pins.returned(), [false; 2]);
                assert_eq!(
                    (f.pins.locked(), f.pins.ready()),
                    (key.is_some(), key.is_some())
                );
                let row = lines.next().unwrap();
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
                assert_eq!(row, format!("{case},{label},{fields},0,115207"));
                if key.is_none() {
                    assert_eq!((f.period, f.high, f.pulses), (0, 0, 0));
                } else {
                    assert!((49..=50).contains(&f.pulses));
                }
                let want = if role.is_none() {
                    Reading::RoleMismatch
                } else if count < 2 {
                    Reading::Starting
                } else if key.is_none() {
                    Reading::Harness
                } else {
                    Reading::Observed
                };
                let report = host.observe(f);
                assert_eq!(report.state, want, "{case} {label} {count}");
                assert_eq!(
                    no_cal.observe(f).state,
                    match want {
                        Reading::Starting | Reading::RoleMismatch => want,
                        _ => Reading::Uncalibrated,
                    }
                );
                let values = if let Some(m) = report.metrics {
                    assert!(matches!(want, Reading::Observed | Reading::Harness));
                    assert!((4998..=5002).contains(&m.supply_mv));
                    if want == Reading::Observed {
                        assert_eq!(m.peak, if case == "Ccs1" { Pilot::B } else { Pilot::C });
                    }
                    let pp = match (side, key) {
                        (Side::Evcc, Some(Harness::Ccs1)) => Proximity::LatchReleased,
                        (Side::Evcc, Some(Harness::Ccs2)) => Proximity::CodeOhms(680),
                        _ => Proximity::Invalid,
                    };
                    assert_eq!(m.pp_state, pp);
                    format!(
                        "{},{},{:?},{},{:?},{}",
                        m.low_mv, m.high_mv, m.peak, m.pp_mv, m.pp_state, m.supply_mv
                    )
                } else {
                    assert!(matches!(want, Reading::Starting | Reading::RoleMismatch));
                    ",,,,,".into()
                };
                let role = role.map_or("Unknown".into(), |s| format!("{s:?}"));
                let key = key.map_or("Unknown".into(), |h| format!("{h:?}"));
                println!(
                    "{case},{label},{count},{},{role},{key},{want:?},{values}",
                    f.ms
                );
                count += 1;
            }
            assert_eq!((count, stream.rejects), (4, 0));
        }
    }
    assert_eq!(lines.next(), None);
}
