//! Closed B1 component sensitivities. Geometry and material assumptions are
//! evidence for a design review, not specifications, power controls, or a
//! macro-model of the PD controller, converter or host.
use super::*;
const SAMPLES: &str = include_str!("../../geometry/cap-samples.csv");
const IN: &str = "TMK325B7226KMHP";
const OUT: &str = "EMK325ABJ476KMHP";
pub(super) fn study(out: &Path) -> R<()> {
    bias(out)?;
    settings(out)?;
    sag(out)?;
    split(out)
}
// Each public curve varies one input at a time. Combining them by
// multiplication is a sensitivity study only. There is no two-dimensional
// vendor guarantee, ageing specification or device qualification implied.
fn curve(part: &str, kind: &str, x: f64) -> f64 {
    let mut found = SAMPLES.lines().skip(1).filter_map(|line| {
        let fields: Vec<_> = line.split(',').collect();
        assert_eq!(fields.len(), 7);
        assert!(fields[5].parse::<f64>().unwrap() <= 0.45);
        if fields[0] == part && fields[1] == kind && fields[2].parse::<f64>().unwrap() == x {
            Some(fields[3].parse::<f64>().unwrap() * 0.01)
        } else {
            None
        }
    });
    let d = found.next().expect("missing public curve sample");
    assert!(found.next().is_none());
    d
}
fn uf(part: &str, v: f64, t: f64, extra: f64) -> f64 {
    let nominal = if part == IN {
        22.
    } else {
        assert_eq!(part, OUT);
        47.
    };
    nominal * (1. + curve(part, "voltage", v) + extra) * (1. + curve(part, "temperature", t))
}
fn bias(out: &Path) -> R<()> {
    let mut caps=String::from("population,net_V,temp_C,initial_factor,extra_retention,bias_shift_pct_pt,estimated_uF,comparison_uF,margin_uF,within_screen\n");
    let mut steps=String::from("population,role,initial_A,final_A,bias_V,assumed_output_uF,assumed_ESR_mohm,headroom_mV,unassisted_bound_us\n");
    for (name, n, m, input) in [
        ("C8_C46", 0, 2, true),
        ("C8_C46_C49", 0, 3, true),
        ("C9_C47", 2, 0, false),
        ("C9_C47_C48", 3, 0, false),
        ("C9_C47_C48_C11", 3, 1, false),
    ] {
        let (volts, check) = if input {
            ([8.55, 9., 9.45], 20.)
        } else {
            ([4.75, 5., 5.25], 35.)
        };
        for v in volts {
            for t in [0., 25., 50., 65., 85.] {
                for initial in [0.9, 1., 1.1] {
                    for retention in [0.90, 1.] {
                        for shift in [-2., 0., 2.] {
                            let bias = shift / 100.;
                            let a = if n > 0 { uf(OUT, v, t, bias) } else { 0. };
                            let b = if m > 0 { uf(IN, v, t, bias) } else { 0. };
                            let cap = (a * n as f64 + b * m as f64) * initial * retention;
                            writeln!(caps,"{name},{v},{t},{initial},{retention},{shift},{cap:.4},{check},{:.4},{}",cap-check,cap>=check)?;
                        }
                    }
                }
            }
            if !input && v == 5. {
                let cap = uf(OUT, v, 25., 0.) * n as f64 + uf(IN, v, 25., 0.) * m as f64;
                for role in ["EVCC", "SECC"] {
                    let matrix = read(role);
                    for (start, stop) in [(1.15, 2.35), (2.35, 1.15), (1.15, 2.70), (2.70, 1.15)] {
                        let up = stop > start;
                        let p = Power {
                            v_oc: if up { 8.55 } else { 9.45 },
                            rail_sign: if up { -1. } else { 1. },
                            ..study::loaded(start)
                        };
                        let rail = operating(p, role, &matrix).cm4;
                        let room = if up { rail - 4.75 } else { 5.25 - rail };
                        for esr in [5., 25., 50.] {
                            let delta = (stop - start).abs();
                            let us = cap * (room / delta - esr / 1000.).max(0.);
                            writeln!(
                                steps,
                                "{name},{role},{start},{stop},{v},{cap:.4},{esr},{:.4},{us:.5}",
                                room * 1000.
                            )?;
                        }
                    }
                }
            }
        }
    }
    fs::write(out.join("capacitor-bias.csv"), caps)?;
    fs::write(out.join("capacitor-steps.csv"), steps)?;
    Ok(())
}

fn settings(out: &Path) -> R<()> {
    // Data sheet Tables 2-4 specify bands at 3.3 V. The additional
    // excitation range and offsets are deliberately hypothetical.
    let mut table=String::from("divider,VDDD_mV,upper_factor,lower_factor,offset_mV,sample_mV,margin_mV,within_static_band\n");
    for (name, bottom, lo, hi) in [
        ("PMIN", 1., 249., 786.),
        ("PMAX", 1., 249., 786.),
        ("ICOARSE", 5.1, 1348., 1920.),
    ] {
        for supply in [3135., 3300., 3465.] {
            for a in [0.99, 1., 1.01] {
                for b in [0.99, 1., 1.01] {
                    for err in [-200., -50., 0., 50., 200.] {
                        let x: f64 = supply * bottom * b / (5.1 * a + bottom * b) + err;
                        let margin = (x - lo).min(hi - x);
                        writeln!(
                            table,
                            "{name},{supply},{a},{b},{err},{x:.4},{margin:.4},{}",
                            margin >= 0.
                        )?;
                    }
                }
            }
        }
    }
    fs::write(out.join("pd-tolerance.csv"), table)?;
    Ok(())
}

// Memory of a single quasi-static enable comparator, with zero propagation
// delay. Re-crossing its rising level says nothing about power-good or OS boot.
fn sag(out: &Path) -> R<()> {
    let mut log=String::from("corner,assumed_hysteresis_mV,rise_V,fall_V,sag_V,return_V,enabled_at_5V,enabled_at_8p55V,enabled_during_sag,enabled_after_return\n");
    for corner in [-1., 0., 1.] {
        let rise = en_v(corner);
        for hys in [50., 100., 150.] {
            let fall = rise * (1. - hys / 1000. / (1.23 + corner * 0.03));
            let en = |on: bool, v: f64| v >= if on { fall } else { rise };
            for dip in [
                0., 4.75, 5., 5.25, 5.5, 5.75, 6., 6.25, 6.5, 6.75, 7., 7.5, 8., 8.55,
            ] {
                for back in [5., 6., 6.25, 6.5, 6.75, 8.55, 9.] {
                    if back < dip {
                        continue;
                    }
                    let a = en(false, 5.);
                    let b = en(a, 8.55);
                    let c = en(b, dip);
                    let d = en(c, back);
                    assert!(!a && b);
                    if dip <= 5. && back == 5. {
                        assert!(!c && !d);
                    }
                    if back >= 8.55 {
                        assert!(d);
                    }
                    writeln!(
                        log,
                        "{corner},{hys},{rise:.5},{fall:.5},{dip},{back},{a},{b},{c},{d}"
                    )?;
                }
            }
        }
    }
    fs::write(out.join("sag.csv"), log)?;
    Ok(())
}
fn split(out: &Path) -> R<()> {
    let mut log=String::from("PLC_mA,control_mA,assumed_high_pin_share_pct,higher_mA,lower_mA,total_within_600mA,each_within_300mA\n");
    // CM4 3V3 output. 78 is the reference input, not a third supply pin.
    // The split is a sensitivity input, not an inferred contact resistance.
    for plc in [150, 200, 250, 300, 400, 450, 500, 550, 575, 600] {
        for control in [12, 25] {
            for share in [50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100] {
                let total = plc + control;
                let high = share * total;
                let low = 100 * total - high;
                writeln!(
                    log,
                    "{plc},{control},{share},{:.2},{:.2},{},{}",
                    high as f64 / 100.,
                    low as f64 / 100.,
                    total <= 600,
                    high <= 30000
                )?;
            }
        }
    }
    fs::write(out.join("pin-sharing.csv"), log)?;
    Ok(())
}
#[test]
fn public_capacitance_samples_have_the_expected_scale() {
    let cin = 3. * uf(IN, 9., 25., 0.);
    let cout = 3. * uf(OUT, 5., 25., 0.) + uf(IN, 5., 25., 0.);
    assert!((cin - 29.172).abs() < 0.001 && (118.2..118.5).contains(&cout));
    assert!(cin * 2. / 3. < 20.);
    assert!(3. * uf(IN, 9.45, 0., -0.02) * 0.9 * 0.9 > 19.);
    assert!(2. * uf(OUT, 5.25, 85., -0.02) * 0.9 * 0.9 > 35.);
}
