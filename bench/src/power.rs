//! B1 power envelope, not a PD protocol emulator or converter macro-model.
mod reserve;
pub(crate) mod study;
use super::{Path, R};
use std::{collections::BTreeMap, fmt::Write as _, fs};
const DC: &str = include_str!("../geometry/dc-transfer.csv");
type Matrix = BTreeMap<(&'static str, &'static str, &'static str), f64>;
fn read(role: &str) -> Matrix {
    let mut a = Matrix::new();
    for l in DC.lines().skip(1) {
        let f = l.split(',').collect::<Vec<_>>();
        if f[0] != role {
            continue;
        }
        assert!(a
            .insert((f[1], f[2], f[3]), f[4].parse().unwrap())
            .is_none());
    }
    for (&(n, k, j), &v) in &a {
        assert!((v - a[&(n, j, k)]).abs() < 1e-5);
    }
    a
}
struct Rail<'a> {
    m: &'a Matrix,
    tf: f64,
}
impl Rail<'_> {
    fn drop_v(&self, net: &str, measure: &str, branches: &[(&str, f64)]) -> f64 {
        self.tf
            * 0.001
            * branches
                .iter()
                .map(|(name, i)| {
                    if *i == 0. {
                        0.
                    } else {
                        self.m[&(net, measure, *name)] * i
                    }
                })
                .sum::<f64>()
    }
}
fn preliminary_trim(ohm: f64) -> f64 {
    0.59 + 1180. / ohm
}
fn buck_set(direction: f64) -> f64 {
    // TI SNVSBC9C 6.5, 7.3.1, Table 7-1. 0.1 percent resistors with opposite tolerances.
    (1. + direction * 0.015)
        * (1. + 10_000. * (1. + direction * 0.001) / (2490. * (1. - direction * 0.001)))
}
fn en_v(s: f64) -> f64 {
    (1.23 + s * 0.03) * (1. + 100_000. * (1. + s * 0.001) / (23700. * (1. - s * 0.001)))
}
#[derive(Clone, Copy)]
struct Power {
    v_oc: f64,
    rs: f64,
    mos: f64,
    buck: f64,
    iso: f64,
    i5: f64,
    i_plc: f64,
    i_pico: f64,
    i_cp: f64,
    i_ctl: f64,
    temp: f64,
    rail_sign: f64,
}
impl Default for Power {
    fn default() -> Self {
        Self {
            v_oc: 9.,
            rs: 0.11,
            mos: 0.015,
            buck: 0.91,
            iso: 0.72,
            i5: 1.15,
            i_plc: 0.15,
            i_pico: 0.075,
            i_cp: 0.013,
            i_ctl: 0.012,
            temp: 35.,
            rail_sign: 0.,
        }
    }
}
struct ResultV {
    iin: f64,
    j1: f64,
    pcb9: f64,
    cm4: f64,
    stamp: f64,
    pico: f64,
    sense: f64,
    loss: f64,
    delta: f64,
}
fn operating(p: Power, role: &str, m: &Matrix) -> ResultV {
    transfer(p, role, m, p.v_oc, 24)
}
fn transfer(p: Power, role: &str, m: &Matrix, mut bus: f64, iterations: u32) -> ResultV {
    let rail = Rail {
        m,
        tf: 1. + 0.00393 * (p.temp - 20.),
    };
    let sign = p.rail_sign;
    // Typical line and load terms plus 25 mV peak ripple assumption and 50 nA bias allowance.
    let vreg = buck_set(sign) * (1. + sign * (0.0015 + 0.0006)) + sign * (0.025 + 0.0005);
    let v3 = 3.3 * (1. + sign * 0.025);
    let vf = 5. * (1. + sign * (0.017 + 0.0002 * (p.temp - 25.).abs())) + sign * 0.015;
    // The CM4 input current already includes conversion for the PLC load.
    let v_idle = vf / 150.;
    let iso5 = i5_aux(p.i_pico, v_idle);
    let i_extra = p.i_ctl;
    let mut j1 = p.v_oc;

    let mut iin = 0.;
    let mut cm4 = 0.;
    let mut stamp = 0.;
    let mut pico = 0.;
    let mut sense = 0.;
    let mut loss = 0.;
    let mut delta = 0.;
    for _ in 0..iterations {
        let i_main = vreg * p.i5 / (p.buck * bus);
        let i_aux = 0.040 + vf * iso5 / (p.iso * bus);
        let ir = if role == "SECC" {
            0.040 + 12. * (12. / 910. + p.i_cp) / (p.iso * bus)
        } else {
            0.
        };
        let ish = i_main + i_aux + 2. * ir;
        let pd_rail = [
            ("buck", i_main),
            ("aux", i_aux),
            ("plus", ir),
            ("minus", ir),
        ];
        let g = [
            ("buck", i_main - p.i5),
            ("cm4", p.i5 - p.i_plc - i_extra),
            ("plc", p.i_plc),
            ("iso", i_extra),
            ("aux", i_aux),
            ("plus", ir),
            ("minus", ir),
        ];
        let dg = |pt: &str| rail.drop_v("DGND", pt, &g);
        let ret = |pt: &str| rail.drop_v("USB_RET", pt, &[("shunt", ish), ("sense", 0.02)]);
        iin = ish + 0.020;
        j1 = p.v_oc - p.rs * iin;
        let in_drop = rail.drop_v("VUSB", "dr", &[("dr", iin)])
            + rail.drop_v("PF_SRC", "pass2", &[("pass2", ish)])
            + 2. * p.mos * ish;
        let sh = 0.005 * (1. + sign * 0.01) * ish;
        let common = j1 - ret("shunt") - sh - in_drop;
        let before = bus;
        bus = common - rail.drop_v("PD_9V", "buck", &pd_rail) - dg("buck");
        delta = (bus - before).abs();
        sense = sh + ret("shunt") - ret("sense") + dg("sense");
        cm4 = vreg - rail.drop_v("V5_HOST", "cm4", &[("cm4", p.i5)]) - dg("cm4") + dg("buck");
        stamp =
            v3 - rail.drop_v("V3_SYS", "plc", &[("plc", p.i_plc), ("iso", i_extra)]) - dg("plc")
                + dg("cm4");
        let field = [("pico", p.i_pico), ("idle", v_idle)];
        pico = vf - rail.drop_v("V5_PILOT", "pico", &field) - rail.drop_v("PE_REF", "pico", &field);
        loss = iin * j1 - vreg * p.i5 - 5. * p.i_pico;
    }
    ResultV {
        iin,
        j1,
        pcb9: bus,
        cm4,
        stamp,
        pico,
        sense,
        loss,
        delta,
    }
}
fn i5_aux(i_pico: f64, idle: f64) -> f64 {
    // Also allow for the switched and monitor branches at J4, evaluated on both boards.
    i_pico + idle + 0.016
}
pub fn evaluate(out: &Path) -> R<()> {
    let mut csv=String::from("role,case,source_V,cable_ohm,cm4_load_A,plc_load_A,assumed_board_C,J1_V,PS1_input_V,total_input_A,host_5V,PLC_3V3,pico_vsys_V,shunt_observed_mV,overhead_W,project_screen\n");
    let nominal = Power::default();
    let heavy = Power {
        v_oc: 8.55,
        rs: 0.17,
        mos: 0.024,
        buck: 0.88,
        iso: 0.65,
        i5: 2.35,
        i_plc: 0.3,
        i_pico: 0.18,
        i_cp: 0.028,
        i_ctl: 0.025,
        temp: 50.,
        rail_sign: -1.,
    };
    let high = Power {
        v_oc: 9.45,
        i5: 0.5,
        i_plc: 0.12,
        temp: 50.,
        rail_sign: 1.,
        ..nominal
    };
    let mut n = 0;
    for role in ["EVCC", "SECC"] {
        let m = read(role);
        for (name, p, expected) in [
            ("nominal", nominal, true),
            ("steady-low", heavy, true),
            ("steady-high", high, true),
            ("stress-load", Power { i5: 3.3, ..heavy }, false),
            ("stress-cable", Power { rs: 0.85, ..heavy }, false),
        ] {
            let a = operating(p, role, &m);
            let good = (4.75..=5.25).contains(&a.cm4)
                && (3.13..=3.46).contains(&a.stamp)
                && (4.6..=5.4).contains(&a.pico)
                && a.pcb9 >= f64::max(en_v(1.) + 0.25, a.cm4 + 1.2)
                && a.iin <= 2.7
                && p.i5 <= 2.7
                && p.i_plc + p.i_ctl <= 0.6;
            writeln!(csv,"{role},{name},{:.3},{:.3},{:.3},{:.3},{},{:.4},{:.4},{:.4},{:.5},{:.5},{:.5},{:.4},{:.4},{}",p.v_oc,p.rs,p.i5,p.i_plc,p.temp,a.j1,a.pcb9,a.iin,a.cm4,a.stamp,a.pico,1000.*a.sense,a.loss,if good{"WITHIN"}else{"BLOCK"})?;
            assert_eq!(good, expected, "unexpected voltage screen {role}/{name}");
            n += 1;
        }
    }
    fs::write(out.join("power.csv"), csv)?;
    let mut trim = String::from("setpoint,nominal_V,screen_low_V,screen_high_V,headroom_V\n");
    for r in [267., 268., 270.] {
        let lo = preliminary_trim(r * 1.001) * (1. - 0.035) - 0.025 - 0.025;
        let hi = preliminary_trim(r * 0.999) * (1. + 0.035) * 1.01 + 0.025;
        writeln!(
            trim,
            "TSR-{r}ohm,{:.6},{lo:.6},{hi:.6},{:.6}",
            preliminary_trim(r),
            f64::min(lo - 4.75, 5.25 - hi)
        )?;
    }
    let lo = buck_set(-1.) * (1. - 0.0021) - 0.0255 - 0.025;
    let hi = buck_set(1.) * (1. + 0.0021) + 0.0255 + 0.050;
    writeln!(
        trim,
        "TPSM53604-10k-2k49,{:.6},{lo:.6},{hi:.6},{:.6}",
        buck_set(0.),
        f64::min(lo - 4.75, 5.25 - hi)
    )?;
    fs::write(out.join("trim-options.csv"), trim)?;
    let mut c = String::from(
        "fraction_retained,input_uF,output_uF,input_at_least_20u,output_at_least_35u\n",
    );
    for factor in [0.20, 0.25, 0.30, 0.35, 0.40, 0.50, 0.70, 1.] {
        writeln!(
            c,
            "{factor},{:.3},{:.3},{},{}",
            66. * factor,
            141. * factor,
            66. * factor >= 20.,
            141. * factor >= 35.
        )?;
    }
    fs::write(out.join("capacitor-derating.csv"), c)?;
    let mut start=String::from("input_slew_ms,downstream_uF,capacitive_A_only,plus_0p5A_load,UVLO_low_V,UVLO_nominal_V,UVLO_high_V\n");
    let cin = 3. * 22. + 47. + 3. * 4.7 + 1.;
    for dt in [0.1, 0.25, 0.5, 1., 2., 5., 10.] {
        let ic = cin * 0.001 * 9. / dt;
        writeln!(
            start,
            "{dt},{cin:.2},{ic:.4},{:.4},{:.4},{:.4},{:.4}",
            ic + 0.5,
            en_v(-1.),
            en_v(0.),
            en_v(1.)
        )?;
    }
    fs::write(out.join("ramp-screen.csv"), start)?;
    println!("DC rail model: {n} checks including four out-of-budget controls");
    straps(out)
}
fn straps(out: &Path) -> R<()> {
    // Datasheet 002-32090 rev. *E, tables 2, 3 and 4. Ratiometric at VDDD = 3.3 V.
    let mut rows =
        String::from("setting,nominal_mV,min_1pct_mV,max_1pct_mV,band_low_mV,band_high_mV\n");
    for (label, up, dn, low, high) in [
        ("MIN_9V", 5100., 1000., 249., 786.),
        ("MAX_9V", 5100., 1000., 249., 786.),
        ("COARSE_3A", 5100., 5100., 1348., 1920.),
        ("FINE_0A", 5100., 0., 0., 248.),
    ] {
        let mid = 3300. * dn / (up + dn);
        let lo = 3300. * dn * 0.99 / (dn * 0.99 + up * 1.01);
        let hi = 3300. * dn * 1.01 / (dn * 1.01 + up * 0.99);
        assert!(lo >= low && hi <= high);
        writeln!(rows, "{label},{mid:.2},{lo:.2},{hi:.2},{low},{high}")?;
    }
    fs::write(out.join("pd-straps.csv"), rows)?;
    let mut table = String::from("source,profile_result\n");
    for (label, profiles) in [
        ("5V-only", &[(5, 3000)][..]),
        ("weak-9V", &[(5, 3000), (9, 2000)]),
        ("9V-3A", &[(5, 3000), (9, 3000)]),
        ("missing-9V", &[(5, 3000), (12, 3000), (20, 3000)]),
        ("9V-and-higher", &[(5, 3000), (9, 3000), (15, 3000)]),
    ] {
        let accept = profiles.iter().any(|&(v, i)| v == 9 && i >= 3000);
        writeln!(
            table,
            "{label},{}",
            if accept { "MATCH" } else { "NO_MATCH" }
        )?;
    }
    fs::write(out.join("pd-expectations.csv"), table)?;
    Ok(())
}
