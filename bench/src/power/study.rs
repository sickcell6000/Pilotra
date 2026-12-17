//! Additional closed load-line, ramp and energy-balance studies. No power
//! controls, board outputs or programmable source. Temperature is a
//! sensitivity input and is NOT a measured board or enclosure temperature.
use super::*;
use crate::Sandbox;
const ROLES: [&str; 2] = ["EVCC", "SECC"];
const INPUT_UF: [f64; 2] = [118.7, 128.1]; // separately checked against KiCad netlists
const OUTPUT_UF: f64 = 163.2;
const LOW: f64 = 8.55;
const HIGH: f64 = 9.45;
const LEADS: [f64; 6] = [0.05, 0.11, 0.17, 0.25, 0.4, 0.85];
const LOADS: [f64; 7] = [0.5, 1.15, 2., 2.35, 2.50, 2.70, 3.30];
const TEMP: [f64; 4] = [0., 25., 50., 65.];
pub(super) fn loaded(i5: f64) -> Power {
    Power {
        v_oc: LOW,
        rs: 0.17,
        mos: 0.024,
        buck: 0.88,
        iso: 0.65,
        i5,
        i_plc: 0.3,
        i_pico: 0.18,
        i_cp: 0.028,
        i_ctl: 0.025,
        temp: 50.,
        rail_sign: -1.,
    }
}
fn violations(p: Power, a: &ResultV) -> [bool; 7] {
    [
        !(4.75..=5.25).contains(&a.cm4),
        !(3.13..=3.46).contains(&a.stamp),
        !(4.6..=5.4).contains(&a.pico),
        a.pcb9 < (en_v(1.) + 0.25).max(a.cm4 + 1.2),
        a.iin > 2.7,
        p.i5 > 2.7,
        p.i_plc + p.i_ctl > 0.60,
    ]
}
// A constant-power load with linear distribution has a bus update of the
// form A - B/V. Evaluate the *existing* rail equations twice to recover A
// and B. Keep the upper (locally stable) root only. Do not interpret a
// diverging fixed-point iterate as a voltage, particularly under overload.
fn solve_dc(p: Power, role: &str, m: &Matrix) -> Option<ResultV> {
    let v = p.v_oc;
    let y1 = transfer(p, role, m, v, 1).pcb9;
    let y2 = transfer(p, role, m, 2. * v, 1).pcb9;
    let a = 2. * y2 - y1;
    let b = 2. * v * (y2 - y1);
    assert!(a > 0. && b > 0.);
    let disc = a * a - 4. * b;
    if disc <= 0. {
        return None;
    }
    let high = 0.5 * (a + disc.sqrt());
    assert!(high < v && high > 0. && b / (high * high) < 1.);
    let y = transfer(p, role, m, high, 1);
    assert!(y.delta < 1e-9);
    Some(y)
}

fn dc(out: &Path) -> R<()> {
    let mut table=String::from("role,cm4_load_A,cable_ohm,cases,within,no_stable_root,rail5_bad,rail3_bad,pilot_bad,headroom_bad,source_budget_bad,load_budget_bad,aux_budget_bad,min_bus_V,max_input_A,min_cm4_V,max_cm4_V,min_plc_V,max_plc_V,max_abs_solver_change_V\n");
    for role in ROLES {
        let m = read(role);
        for i5 in LOADS {
            for rs in LEADS {
                let mut n = 0;
                let mut good = 0;
                let mut no_root = 0;
                let mut fail = [0; 7];
                let (mut bus, mut peak, mut lo, mut hi, mut min3, mut max3, mut max_delta) =
                    (10f64, 0f64, 10f64, 0f64, 10f64, 0f64, 0f64);
                for v_oc in [LOW, 9., HIGH] {
                    for rail_sign in [-1., 0., 1.] {
                        for i_plc in [0.15, 0.3] {
                            for temp in TEMP {
                                for env in [Power::default(), loaded(i5)] {
                                    let p = Power {
                                        i5,
                                        v_oc,
                                        temp,
                                        rs,
                                        rail_sign,
                                        i_plc,
                                        ..env
                                    };
                                    n += 1;
                                    let Some(a) = solve_dc(p, role, &m) else {
                                        no_root += 1;
                                        continue;
                                    };
                                    for value in [a.cm4, a.stamp, a.pico, a.pcb9, a.iin, a.delta] {
                                        assert!(value.is_finite());
                                    }
                                    max_delta = max_delta.max(a.delta);
                                    let blocked = violations(p, &a);
                                    for (counter, flag) in fail.iter_mut().zip(blocked) {
                                        *counter += u32::from(flag)
                                    }
                                    if !blocked.contains(&true) && a.delta < 1e-6 {
                                        good += 1;
                                    }
                                    bus = bus.min(a.pcb9);
                                    peak = peak.max(a.iin);
                                    lo = lo.min(a.cm4);
                                    hi = hi.max(a.cm4);
                                    min3 = min3.min(a.stamp);
                                    max3 = max3.max(a.stamp);
                                }
                            }
                        }
                    }
                }
                assert_eq!(n, 144);
                writeln!(table,"{role},{i5},{rs},{n},{good},{no_root},{},{},{},{},{},{},{},{bus:.5},{peak:.5},{lo:.5},{hi:.5},{min3:.5},{max3:.5},{max_delta:.14}",fail[0],fail[1],fail[2],fail[3],fail[4],fail[5],fail[6])?;
            }
        }
    }
    fs::write(out.join("dc-grid.csv"), table)?;
    Ok(())
}
fn ramp(out: &Path) -> R<()> {
    let mut table=String::from("role,nominal_uF,retained_fraction,step_from_V,source_V,rise_ms,background,other_input_A,ic_A,total_bound_A,min_uniform_rise_ms_for_3A,within_3A\n");
    for (role, cin) in ROLES.into_iter().zip(INPUT_UF) {
        let map = read(role);
        for frac in [0.40, 0.70, 1.0, 1.2] {
            for low in [0., 5.] {
                for v in [LOW, 9., HIGH] {
                    let sustained = operating(
                        Power {
                            v_oc: v,
                            ..loaded(2.35)
                        },
                        role,
                        &map,
                    )
                    .iin;
                    for (label, base) in [("zero", 0.), ("partial", 0.5), ("stacked", sustained)] {
                        let charge = cin * frac * (v - low) * 0.001;
                        assert!(base < 3.);
                        for ms in [0.1, 0.25, 0.5, 1., 2., 5., 10.] {
                            let ic = charge / ms;
                            let bound = ic + base;
                            writeln!(table,"{role},{cin},{frac},{low},{v},{ms},{label},{base:.6},{ic:.6},{bound:.6},{:.6},{}",charge/(3.-base),bound<=3.)?;
                        }
                    }
                }
            }
        }
    }
    fs::write(out.join("inrush.csv"), table)?;
    Ok(())
}
fn thermal(out: &Path) -> R<()> {
    let mut table=String::from("load_A,assumed_ambient_C,efficiency,theta_assumed_K_per_W,loss_W,estimated_junction_C,margin_to_125C_K,max_theta_for_125C_K_per_W,below_125C\n");
    // TI reference theta is for a different 75 x 75 mm 2 oz evaluation
    // geometry. The other values are sensitivities, not inferred from B1.
    for amps in LOADS {
        for temp in TEMP {
            for efficiency in [0.85, 0.88, 0.91, 0.94] {
                let loss = buck_set(1.) * amps * (1. / efficiency - 1.);
                let max = (125. - temp) / loss;
                for theta in [19.5, 30., 40., 50.] {
                    let junction = temp + loss * theta;
                    writeln!(table,"{amps},{temp},{efficiency},{theta},{loss:.5},{junction:.3},{:.3},{max:.3},{}",125.-junction,junction<125.)?;
                }
            }
        }
    }
    fs::write(out.join("thermal.csv"), table)?;
    Ok(())
}

// The output rail initially supports the whole *increment* of an abrupt load
// with its capacitor. This bound ignores converter response and on-module
// capacitance. Never label a failed bound as a measured CM4 reset.
fn bound(step: f64, us: f64, uf: f64, esr: f64) -> f64 {
    step * (us / uf + esr)
}
fn transient(out: &Path) -> R<()> {
    let mut table=String::from("role,initial_A,final_A,initial_V,steady_after_V,output_uF,retained_fraction,ESR_mohm,unassisted_us,step_bound_mV,worst_V,within_4p75_to_5p25,ngspice_delta_mV\n");
    let scratch = Sandbox::create()?;
    for role in ROLES {
        let m = read(role);
        for (a, b) in [(1.15, 2.35), (1.15, 2.7), (2.35, 1.15), (2.7, 1.15)] {
            let p = if b > a {
                loaded(a)
            } else {
                Power {
                    v_oc: HIGH,
                    rail_sign: 1.,
                    ..loaded(a)
                }
            };
            let init = operating(p, role, &m).cm4;
            let final_v = operating(Power { i5: b, ..p }, role, &m).cm4;
            for frac in [0.30, 0.50, 0.70, 1.] {
                let cap = OUTPUT_UF * frac;
                for mohm in [5., 25., 50.] {
                    let esr = mohm * 0.001;
                    for us in [2., 5., 10., 25., 50., 100.] {
                        let step = b - a;
                        let excursion = bound(step, us, cap, esr);
                        let extreme = if b > a {
                            final_v.min(init - excursion)
                        } else {
                            final_v.max(init - excursion)
                        };
                        let mut cross = String::new();
                        if mohm == 25. && us == 25. {
                            // Independent ideal-C pulse. Read on the constant
                            // portion at 26 us. The first 2 ns are a linear edge.
                            let deck=format!("fixed synthetic capacitor balance\nC1 c 0 {cap}u ic={init}\nR1 c out {esr}\nI1 out 0 PWL(0 0 0.999u 0 1.001u {step} 27u {step})\n.tran 0.005u 26u 0 0.005u uic\n.control\nset wr_singlescale\nset numdgt=15\nrun\nwrdata traces.dat v(out)\nquit\n.endc\n.end\n");
                            let data = scratch.run(&deck, 2)?;
                            let end = data.last().ok_or("empty pulse")?;
                            assert!((end[0] * 1e6 - 26.).abs() < 1e-6);
                            let error = 1000. * (end[1] - (init - excursion));
                            assert!(error.abs() < 0.02, "capacitor cross-check error {error} mV");
                            cross = format!("{error:.8}");
                        }
                        writeln!(table,"{role},{a},{b},{init:.6},{final_v:.6},{cap:.4},{frac},{mohm},{us},{:.5},{extreme:.6},{},{cross}",excursion*1000.,(4.75..=5.25).contains(&extreme))?;
                    }
                }
            }
        }
    }
    fs::write(out.join("load-step.csv"), table)?;
    Ok(())
}

fn contract(out: &Path) -> R<()> {
    let mut table=String::from("fixed_9V_advertised_mA,advertises_higher,other_5V,contract_accepted,source_ready,rail_observed_V,project_condition\n");
    // Project eligibility only; not negotiation firmware. A higher optional
    // profile, a 5 V fallback or an accepted offer without ready is insufficient.
    let mut n = 0;
    for offered in [0, 1500, 2000, 2500, 2900, 3000, 3250, 5000] {
        for bits in 0..16 {
            let b = |v| bits & (1 << v) != 0;
            for mv in [0, 5000, 8100, 8549, 8550, 9000, 9450, 9451, 12000] {
                let eligible =
                    offered >= 3000 && b(1) && b(2) && b(3) && (8550..=9450).contains(&mv);
                n += usize::from(eligible);
                writeln!(
                    table,
                    "{offered},{},{},{},{},{:.3},{}",
                    b(0),
                    b(1),
                    b(2),
                    b(3),
                    f64::from(mv) / 1000.,
                    if eligible { "matched" } else { "outside" }
                )?;
            }
        }
    }
    assert_eq!(n, 18);
    fs::write(out.join("pd-conditions.csv"), table)?;
    Ok(())
}
pub(crate) fn study(out: &Path) -> R<()> {
    dc(out)?;
    ramp(out)?;
    thermal(out)?;
    transient(out)?;
    contract(out)?;
    super::reserve::study(out)?;
    println!("Power sensitivity and reference pulse checks complete");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_input_estimates_and_symmetric_charge() {
        assert_ne!(INPUT_UF[0], INPUT_UF[1]);
        assert!((bound(1., 10., 100., 0.01) - 0.11).abs() < 1e-12);
        assert_eq!(bound(1.2, 25., 80., 0.02), -bound(-1.2, 25., 80., 0.02));
    }
    #[test]
    fn load_line_has_a_checked_fixed_point_or_no_stable_root() {
        for role in ROLES {
            let m = read(role);
            for p in [
                Power::default(),
                loaded(2.35),
                loaded(2.7),
                Power {
                    rs: 0.4,
                    ..loaded(2.35)
                },
            ] {
                let reference = operating(p, role, &m);
                let direct = solve_dc(p, role, &m).unwrap();
                assert!((direct.pcb9 - reference.pcb9).abs() < 1e-8);
                assert!((direct.iin - reference.iin).abs() < 1e-8);
            }
            assert!(solve_dc(
                Power {
                    rs: 0.85,
                    rail_sign: 1.,
                    ..loaded(3.3)
                },
                role,
                &m
            )
            .is_none());
        }
    }
    #[test]
    fn old_stress_controls_still_block() {
        for role in ROLES {
            let m = read(role);
            for (p, ok) in [
                (loaded(2.35), true),
                (loaded(3.3), false),
                (
                    Power {
                        rs: 0.85,
                        ..loaded(2.35)
                    },
                    false,
                ),
            ] {
                let a = operating(p, role, &m);
                assert_eq!(!violations(p, &a).contains(&true), ok);
                assert!(a.delta < 1e-6);
            }
        }
    }
}
