//! Compare virtual measurements from the passive observer with the fixed
//! 30-row low-voltage study. PP changes, other readiness hints are held fixed.
//! Only reads the local test directory. No hardware I/O or control interface.
use pilot_b1_sense::{
    observation::{Calibration, Decoder, Monitor, Reading, N},
    Harness, Pilot, Proximity, Side,
};
use std::fs;

fn main() {
    let samples = fs::read_to_string("reports/parity/verification/sense/pp-inlets.csv").unwrap();
    let mut data = samples.lines();
    assert_eq!(data.next(),Some("inlet_example,cable_example,role,observation,plug_ohm,rail_V,expected,decoded,pp_model_mV,pp_spice_mV,difference_mV,compared"));
    let mut totals = [0; 4];
    println!("case,harness,observation,plug_ohm,rail_V,expected,spice_pp_mV,adc_code,measured_pp_mV,measured_rail_mV,error_mV,measured_label,comparison_to_expected,comparison_to_static,monitor,validated_reports");
    for i in 1..=30 {
        let row: Vec<_> = data.next().unwrap().split(',').collect();
        assert_eq!(row.len(), 12);
        let case = format!("PP{i:02}");
        let rail = (row[5].parse::<f64>().unwrap() * 1000.0).round() as i32;
        let target = row[9].parse::<f64>().unwrap();
        let h = match row[2] {
            "Ccs1" => Harness::Ccs1,
            "Ccs2" => Harness::Ccs2,
            _ => panic!("harness"),
        };
        let coded = match row[3] {
            "additional_coding" => true,
            "baseline" => false,
            _ => panic!("unknown model"),
        };
        let expected = match (h, row[4]) {
            (_, "0") => Proximity::Open,
            (Harness::Ccs1, "150") => Proximity::LatchReleased,
            (Harness::Ccs1, "480") => Proximity::LatchPressed,
            (Harness::Ccs2, "1500") => Proximity::CodeOhms(1500),
            _ => panic!("not a reference condition"),
        };
        assert_eq!(format!("{expected:?}"), row[6]);
        let raw = fs::read(format!("reports/pp-fixtures/{case}-EVCC.bin")).unwrap();
        assert_eq!(raw.len(), N * 4);
        let mut decoder = Decoder::default();
        let mut host = Monitor::new(Side::Evcc, Calibration::new(3300, 3300));
        let mut count = 0;
        for (n, x) in raw.into_iter().enumerate() {
            let Some(f) = decoder.push(x) else { continue };
            count += 1;
            assert_eq!(n + 1, N * count as usize);
            assert_eq!((f.seq, f.ms, f.fault), (count - 1, 50 * count - 30, 0));
            assert_eq!(f.pins.role(), Some(Side::Evcc));
            assert_eq!(f.pins.harness(), Some(h));
            assert!(f.pins.locked() && f.pins.ready());
            assert_eq!(f.pins.returned(), [false; 2]);
            assert_eq!(f.pp, (target * 3.0 / 5.0 * 4095.0 / 3300.0).round() as u16);
            assert_eq!(f.supply, (f64::from(rail) * 4095.0 / 6600.0).round() as u16);
            let report = host.observe(f);
            if count <= 2 {
                assert_eq!(report.state, Reading::Starting);
                assert!(report.metrics.is_none());
                continue;
            }
            let m = report.metrics.unwrap();
            let delta = f64::from(m.pp_mv) - target;
            assert!(delta.abs() <= 1.2);
            assert!((m.supply_mv as i32 - rail).abs() <= 2);
            assert_eq!(
                m.peak,
                if h == Harness::Ccs1 {
                    Pilot::B
                } else {
                    Pilot::C
                }
            );
            assert_eq!(format!("{:?}", m.pp_state), row[7]);
            let matches = m.pp_state == expected;
            let good = matches!(
                m.pp_state,
                Proximity::LatchReleased | Proximity::CodeOhms(1500)
            );
            assert_eq!(
                report.state,
                if good {
                    Reading::Observed
                } else {
                    Reading::Proximity
                }
            );
            if !matches {
                assert!(coded && m.pp_state == Proximity::Invalid);
            }
            assert_eq!(row[11], if matches { "match" } else { "mismatch" });
            if count == 4 {
                totals[usize::from(coded) * 2 + usize::from(!matches)] += 1;
                println!("{case},{h:?},{},{},{},{expected:?},{},{},{},{},{delta:.5},{:?},{},match,{:?},{count}",row[3],row[4],row[5],row[9],f.pp,m.pp_mv,m.supply_mv,m.pp_state,row[11],report.state);
            }
        }
        assert_eq!((count, decoder.rejects), (4, 0));
    }
    assert!(data.next().is_none());
    assert_eq!(totals, [15, 0, 6, 9]);
}
