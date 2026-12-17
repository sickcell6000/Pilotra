//! Closed tolerance check for the existing PP equivalent circuit. The labels
//! are fixture states only. No cable rating or locking approval follows.
use super::*;
use pilot_b1_sense::{adc_mv, pp_mv};
const SPICE: &str = include_str!("../../reports/circuits/pp-sweep.csv");
fn expected(h: Harness, ohm: i32) -> Proximity {
    match (h, ohm) {
        (_, 0) => Proximity::Open,
        (_, -1) => Proximity::Invalid,
        (Harness::Ccs1, 150) => Proximity::LatchReleased,
        (Harness::Ccs1, 480) => Proximity::LatchPressed,
        (Harness::Ccs2, 100 | 220 | 680 | 1500) => Proximity::CodeOhms(ohm as u16),
        _ => unreachable!(),
    }
}
#[derive(Clone, Copy)]
struct Trial {
    h: Harness,
    ohm: i32,
    rail: f64,
    load_percent: f64,
    adc_codes: i32,
}
impl Trial {
    fn sample(&self, mask: Option<u32>) -> (f64, f64, u32, u32, Proximity) {
        self.sample_with(mask, 0.)
    }
    fn sample_with(
        &self,
        mask: Option<u32>,
        extra_siemens: f64,
    ) -> (f64, f64, u32, u32, Proximity) {
        let sign = |i: u32| mask.map_or(0., |bits| if (bits & (1 << i)) == 0 { -1. } else { 1. });
        let r = |v: f64, i| v * (1. + 0.001 * sign(i));
        let adc = 3300. + 100. * sign(0);
        let driver = r(330., 1) + 0.1;
        let (monitor, local) = if self.h == Harness::Ccs1 {
            (r(250000., 2), r(2700., 3))
        } else {
            (1e10, 1e10)
        };
        let high = r(100000., 4);
        let low = r(150000., 5);
        let load = match self.ohm {
            0 => 1e10,
            -1 => 0.2,
            _ => self.ohm as f64 * (1. + self.load_percent * 0.01 * sign(6)),
        };
        let point = self.rail * 1000.
            / (1.
                + driver
                    * (1. / (low + high) + 1. / load + 1. / monitor + 1. / local + extra_siemens));
        let buffered = (point * low / (high + low) + sign(7) * 2.).clamp(15., adc - 15.);
        let ra = r(33000., 8);
        let rb = r(33000., 9);
        let actual_ref = adc - 10. - 10. * sign(10);
        let supplied = (actual_ref + 5. * sign(11)).round() as u16;
        let digit = |v: f64, i| {
            ((4095. * v / actual_ref).round() + sign(i) * f64::from(self.adc_codes))
                .clamp(0., 4095.) as u16
        };
        let rail = 2 * adc_mv(digit(self.rail * 1000. * rb / (ra + rb), 12), supplied) as u32;
        let mv = pp_mv(digit(buffered, 13), supplied);
        let outcome = mv.map_or(Proximity::Invalid, |v| {
            proximity(Side::Evcc, self.h, v, rail)
        });
        if let Some(pp) = mv {
            assert_eq!(proximity(Side::Secc, self.h, pp, rail), Proximity::Invalid);
        }
        (point, buffered, mv.unwrap_or(0), rail, outcome)
    }
}

fn fixtures() -> impl Iterator<Item = Trial> {
    SPICE.lines().skip(1).map(|line| {
        let fields = line.split(',').collect::<Vec<_>>();
        let h = match fields[0] {
            "Ccs1" => Harness::Ccs1,
            "Ccs2" => Harness::Ccs2,
            _ => panic!("unknown fixture"),
        };
        let t = Trial {
            h,
            ohm: fields[1].parse().unwrap(),
            rail: fields[2].parse().unwrap(),
            load_percent: 0.,
            adc_codes: 0,
        };
        let (v, a, _, _, label) = t.sample(None);
        assert!((v - 1000. * fields[3].parse::<f64>().unwrap()).abs() < 0.1);
        assert!((a - 1000. * fields[4].parse::<f64>().unwrap()).abs() < 0.1);
        assert_eq!(label, expected(h, t.ohm));
        assert_eq!(format!("{label:?}"), fields[6]);
        t
    })
}
pub fn review(out: &Path) -> R<()> {
    let mut table=String::from("harness,fixture_ohm,rail_V,load_assumed_pct,adc_error_codes,reference_mV,corners,correct,unexpected_invalid,wrong_valid_label,min_read_mV,max_read_mV,rail_min_mV,rail_max_mV\n");
    let count = 1u32 << 14;
    let mut points = 0usize;
    for base in fixtures() {
        points += 1;
        let goal = expected(base.h, base.ohm);
        for load_percent in [1., 3., 5., 10.] {
            if base.ohm <= 0 && load_percent != 1. {
                continue;
            }
            for adc_codes in [4, 8, 16] {
                let t = Trial {
                    load_percent,
                    adc_codes,
                    ..base
                };
                let mut ok = 0;
                let mut invalid = 0;
                let mut other = 0;
                let (mut min, mut max, mut low, mut high) = (u32::MAX, 0, u32::MAX, 0);
                for mask in 0..count {
                    let (_, _, v, rail, status) = t.sample(Some(mask));
                    if status == goal {
                        ok += 1
                    } else if status == Proximity::Invalid {
                        invalid += 1
                    } else {
                        other += 1
                    }
                    min = min.min(v);
                    max = max.max(v);
                    low = low.min(rail);
                    high = high.max(rail);
                }
                assert_eq!(ok + invalid + other, count);
                let tolerance = if base.ohm > 0 { load_percent } else { 0. };
                writeln!(table,"{:?},{},{},{tolerance},{adc_codes},5,{count},{ok},{invalid},{other},{min},{max},{low},{high}",base.h,base.ohm,base.rail)?;
            }
        }
    }
    assert_eq!(points, 30);
    fs::write(out.join("pp-extended.csv"), table)?;
    installed(out)?;
    println!("PP nominal equivalents verified against {points} SPICE fixtures");
    Ok(())
}

// Non-operational load comparison. An inlet's documented equivalent can
// already be represented in the fixture, or it can appear as an additional
// shunt at the observer. Which case applies depends on the unseen harness.
// This study never changes the decoder or the existing project netlists.
fn equivalent(h: Harness) -> f64 {
    if h == Harness::Ccs1 {
        2700.
    } else {
        4700.
    }
}
fn installed(out: &Path) -> R<()> {
    const AUX: &str = include_str!("../circuits/aux-lv.cir");
    let sandbox = Sandbox::create()?;
    let mut nominal=String::from("inlet_example,cable_example,role,observation,plug_ohm,rail_V,expected,decoded,pp_model_mV,pp_spice_mV,difference_mV,compared\n");
    let mut grid=String::from("harness,plug_ohm,rail_V,load_assumed_pct,additional_inlet_assumed_pct,adc_error_codes,reference_mV,corners,correct,unexpected_invalid,wrong_valid_label,minimum_pp_mV,maximum_pp_mV\n");
    let mut controls = 0;
    let mut expanded = 0;
    for mut base in fixtures() {
        use Harness::*;
        let (inlet, cable, sh, monitor) = match (base.h, base.ohm) {
            (Ccs1, 150 | 480 | 0) => ("1211606", "1105880", 2700., 250000.),
            (Ccs2, 1500 | 0) => ("1211220", "1106637", 1e10, 1e10),
            _ => continue,
        };
        let want = expected(base.h, base.ohm);
        for extra in [false, true] {
            let ext = if extra { 1. / equivalent(base.h) } else { 0. };
            let load = if base.ohm == 0 {
                1e10
            } else {
                f64::from(base.ohm)
            };
            let total = 1. / (1. / load + ext);
            let deck = AUX.replace(
                ".param VF=5 F3=3.3 H1SH=2700 LOAD1=150 SCAN=250k",
                &format!(
                    ".param VF={} F3=3.3 H1SH={sh} LOAD1={total} SCAN={monitor}",
                    base.rail
                ),
            );
            assert_ne!(deck, AUX);
            let traces = sandbox.run(&deck, 12)?;
            let sample = nearest(&traces, 4000.);
            let (analog, buffered, _, _, state) = base.sample_with(None, ext);
            let diff = (analog - sample[1] * 1000.).abs();
            assert!(diff < 0.12 && (buffered - sample[2] * 1000.).abs() < 0.12);
            let mv =
                pp_mv((sample[2] * 4095. / 3.3).round() as u16, 3300).ok_or("no PP reading")?;
            let label = proximity(Side::Evcc, base.h, mv, (sample[3] * 2000.).round() as u32);
            assert_eq!(label, state);
            if !extra {
                assert_eq!(want, state);
                controls += 1;
            } else {
                expanded += 1;
            }
            let mode = if extra {
                "additional_coding"
            } else {
                "baseline"
            };
            writeln!(nominal,"{inlet},{cable},{:?},{mode},{},{},{want:?},{state:?},{analog:.5},{:.5},{diff:.5},{}",
                base.h,base.ohm,base.rail,sample[1]*1000.,if state==want{"match"}else{"mismatch"})?;
        }
        let tolerances: &[f64] = if base.ohm == 0 { &[0.] } else { &[1., 5., 10.] };
        for &load in tolerances {
            for local in [1., 5., 10.] {
                for codes in [4, 8, 16] {
                    base.load_percent = load;
                    base.adc_codes = codes;
                    let mut counts = [0usize; 3];
                    let (mut lowest, mut highest) = (u32::MAX, 0u32);
                    let n = 1u32 << 15;
                    for mask in 0..n {
                        let side = if mask & (1 << 14) == 0 { -1. } else { 1. };
                        let ext = 1. / (equivalent(base.h) * (1. + side * local / 100.));
                        let (_, _, pp, _, label) = base.sample_with(Some(mask), ext);
                        counts[if label == want {
                            0
                        } else if label == Proximity::Invalid {
                            1
                        } else {
                            2
                        }] += 1;
                        lowest = lowest.min(pp);
                        highest = highest.max(pp);
                    }
                    let [good, invalid, different] = counts;
                    writeln!(grid,"{:?},{},{},{load},{local},{codes},5,{n},{good},{invalid},{different},{lowest},{highest}",base.h,base.ohm,base.rail)?;
                }
            }
        }
    }
    assert_eq!((controls, expanded), (15, 15));
    fs::write(out.join("pp-inlets.csv"), nominal)?;
    fs::write(out.join("pp-inlet-grid.csv"), grid)?;
    Ok(())
}

#[test]
fn reference_pp_grid_reproduces_ngspice() {
    let data = fixtures().collect::<Vec<_>>();
    assert_eq!(data.len(), 30);
    for p in data {
        let (_, _, _, rail, state) = p.sample(None);
        assert!((rail as f64 - p.rail * 1000.).abs() < 3.);
        assert_eq!(expected(p.h, p.ohm), state);
    }
}
