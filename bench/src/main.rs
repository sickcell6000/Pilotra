//! Closed, low voltage engineering bench. No GPIO, fieldbus or network.
use pilot_b1_sense::{
    cp_mv, negative_valid, pilot, proximity, pwm_valid, Harness, Pilot, Proximity, Side,
};
use std::{
    env,
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
struct Sandbox(PathBuf);
impl Sandbox {
    fn create() -> R<Self> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path = env::temp_dir().join(format!("pilot-b1-{}-{}", std::process::id(), nonce));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
    fn run(&self, deck: &str, nd: usize) -> R<Vec<Vec<f64>>> {
        let p = &self.0;
        let raw = p.join("traces.dat");
        if raw.exists() {
            fs::remove_file(&raw)?;
        }
        fs::write(p.join("case.cir"), deck)?;
        let c = Command::new("ngspice")
            .args(["-n", "-b", "-o", "case.log", "case.cir"])
            .current_dir(p)
            .output()?;
        let log = fs::read_to_string(p.join("case.log"))?;
        if !c.status.success()
            || !raw.exists()
            || log.contains("aborted")
            || log.contains("Error:")
            || log.contains("timestep too small")
        {
            return Err(format!("ngspice failed\n{log}").into());
        }
        let mut v = Vec::new();
        for line in fs::read_to_string(raw)?.lines() {
            let data = line
                .split_ascii_whitespace()
                .map(str::parse::<f64>)
                .collect::<Result<Vec<_>, _>>()?;
            if data.len() != nd || data.iter().any(|a| !a.is_finite()) {
                return Err("unusable trace row".into());
            }
            v.push(data);
        }
        if v.is_empty() || v.windows(2).any(|w| w[0][0] > w[1][0]) {
            return Err("time not increasing".into());
        }
        Ok(v)
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        for name in ["case.cir", "case.log", "traces.dat"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}
fn nearest(rows: &[Vec<f64>], us: f64) -> &[f64] {
    let ix = rows.partition_point(|r| r[0] * 1e6 < us);
    if ix == 0 || (ix < rows.len() && (rows[ix][0] * 1e6 - us) < (us - rows[ix - 1][0] * 1e6)) {
        &rows[ix]
    } else {
        &rows[ix - 1]
    }
}
fn calibrated(v: f64, v3: f64) -> i32 {
    let mv = (v3 * 1000.).round() as u16;
    let code = (v / v3 * 4095.).round().clamp(0., 4095.) as u16;
    cp_mv(code, mv, mv).unwrap_or(-99999)
}
const PAIR: &str = include_str!("../circuits/pair.cir");
#[derive(Clone, Copy)]
struct Config {
    cap: f64,
    pos: f64,
    neg: f64,
    ron: f64,
    load: f64,
    ve: f64,
    vs: f64,
    temp: i32,
    delay: f64,
    bypass: f64,
    short: f64,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            cap: 2.,
            pos: 12.,
            neg: 12.,
            ron: 18.,
            load: 1.,
            ve: 3.3,
            vs: 3.3,
            temp: 25,
            delay: 1.,
            bypass: 1e10,
            short: 1e10,
        }
    }
}
impl Config {
    fn render(&self) -> String {
        let mut prior = 0;
        let mut result = String::new();
        for line in PAIR.lines() {
            if !line.starts_with(".param ") {
                result.push_str(line);
                result.push('\n');
                continue;
            }
            prior += 1;
            match prior {
                1 => writeln!(
                    result,
                    ".param CEXT={}n POS={} NEG={} RDRV={} LOAD={}",
                    self.cap, self.pos, self.neg, self.ron, self.load
                ),
                2 => writeln!(
                    result,
                    ".param V3E={} V3S={} TC={} TR={}",
                    self.ve, self.vs, self.temp, self.delay
                ),
                3 => writeln!(
                    result,
                    ".param RDIODE={} RFAULT={}",
                    self.bypass, self.short
                ),
                _ => unreachable!(),
            }
            .unwrap();
        }
        assert_eq!(prior, 3);
        result
    }
}
#[derive(Debug)]
struct Frame {
    b: i32,
    c: i32,
    negative: i32,
    duty_us: f64,
    period: f64,
    recovers: bool,
    ok: bool,
}
fn measure(v: &[Vec<f64>], id: usize, supply: f64) -> Frame {
    let edge = 5 + id;
    let sense = 3 + id;
    let first = |from: f64, high: bool| {
        v.iter()
            .skip(v.partition_point(|r| r[0] * 1e6 < from))
            .find(|r| (r[edge] > 1.6) == high)
            .map_or(f64::INFINITY, |r| r[0] * 1e6)
    };
    let mut prev = 0.;
    let mut b = -99999;
    let mut c = -99999;
    let mut negative = -99999;
    let mut duty_us = 0.;
    let mut period = 0.;
    let mut ok = pilot(calibrated(nearest(v, 730.)[sense], supply)) == Pilot::B;
    if id == 1 {
        ok &= nearest(v, 160.)[edge] < 0.3;
    } else {
        ok &= pilot(calibrated(nearest(v, 160.)[sense], supply)) == Pilot::A;
    }
    for idx in 2..=8 {
        let head = idx as f64 * 1000.;
        let rise = first(head - 120., true);
        if !(head..head + 26.).contains(&rise) {
            ok = false;
            continue;
        }
        let fall = first(rise + 1., false);
        if !(head..head + 100.).contains(&fall) {
            ok = false;
            continue;
        }
        let dt = fall - rise;
        let hi = calibrated(nearest(v, rise + 24.)[sense], supply);
        let lo = calibrated(nearest(v, rise + 144.)[sense], supply);
        let target = if (4..=6).contains(&idx) {
            Pilot::C
        } else {
            Pilot::B
        };
        if idx == 2 {
            b = hi;
        }
        if idx == 5 {
            c = hi;
            negative = lo;
            duty_us = dt;
            period = rise - prev;
        }
        if idx > 2 {
            ok &= pwm_valid((rise - prev).round() as u32, dt.round() as u32);
        }
        ok &= negative_valid(lo) && pilot(hi) == target;
        prev = rise;
    }
    let recovers = if id == 1 {
        nearest(v, 9590.)[edge] < 0.3
    } else {
        pilot(calibrated(nearest(v, 9590.)[sense], supply)) == Pilot::A
    };
    Frame {
        b,
        c,
        negative,
        duty_us,
        period,
        recovers,
        ok,
    }
}
fn pairs(out: &Path, scratch: &Sandbox) -> R<()> {
    let def = Config::default();
    assert!(PAIR.contains("R81 E_CP 0 330k") && PAIR.contains("R56 V_MID 0 12.4k"));
    let mut cases = vec![("nominal".to_string(), def, Some(true))];
    for cap in [
        0.2, 0.5, 1., 3., 4., 5., 6., 7., 8., 9., 10., 12., 15., 20., 33., 47.,
    ] {
        cases.push((format!("cext-{cap}n"), Config { cap, ..def }, None))
    }
    for (id, data, expect) in [
        (
            "low-rails",
            Config {
                pos: 11.65,
                neg: 11.65,
                ron: 48.,
                load: 0.999,
                ve: 3.2,
                vs: 3.4,
                temp: 65,
                delay: 2.,
                ..def
            },
            Some(true),
        ),
        (
            "high-rails",
            Config {
                pos: 12.35,
                neg: 12.35,
                ron: 8.,
                load: 1.001,
                ve: 3.4,
                vs: 3.2,
                temp: 0,
                delay: 0.7,
                ..def
            },
            Some(true),
        ),
        ("diode-bypass", Config { bypass: 0.1, ..def }, Some(false)),
        ("cp-short", Config { short: 1., ..def }, Some(false)),
        ("open-load", Config { load: 1e6, ..def }, Some(false)),
        ("low-negative", Config { neg: 9.7, ..def }, Some(false)),
        ("wrong-bias", Config { pos: 10.2, ..def }, Some(false)),
    ] {
        cases.push((id.into(), data, expect));
    }
    let mut compare = String::from(
        "CEXT_nF,R56_kohm,R81_kohm,idle_before,disconnect_fall_us,CP_B_V,CP_C_V,CP_negative_V\n",
    );
    for cap in [2., 4., 5., 8., 10., 15.] {
        for (mid, extra) in [
            (10., 1e7),
            (12.4, 1e7),
            (12.4, 470.),
            (12.4, 330.),
            (12.4, 220.),
        ] {
            let dd = Config { cap, ..def }
                .render()
                .replace("R56 V_MID 0 12.4k", &format!("R56 V_MID 0 {mid}k"))
                .replace("R81 E_CP 0 330k", &format!("R81 E_CP 0 {extra}k"));
            let dd = dd.replace(".tran 0.25u 9.6m 0 0.25u", ".tran 0.5u 14m 0 0.5u");
            let vv = scratch.run(&dd, 11)?;
            let at = vv
                .iter()
                .find(|r| r[0] >= 0.0084 && r[6] < 1.6)
                .map_or(String::from("no_fall_5600us"), |r| {
                    format!("{:.2}", r[0] * 1e6 - 8400.)
                });
            writeln!(
                compare,
                "{cap},{mid},{extra},{},{at},{:.5},{:.5},{:.5}",
                if nearest(&vv, 180.)[6] > 1.6 {
                    "HIGH"
                } else {
                    "LOW"
                },
                nearest(&vv, 2040.)[2],
                nearest(&vv, 5040.)[2],
                nearest(&vv, 5180.)[2]
            )?;
        }
    }
    fs::write(out.join("cp-options.csv"), compare)?;
    let mut results=String::from("case,cap_nF,pos_V,neg_magnitude_V,output_ohm,diode_temp_C,station_A_mV,station_B_mV,vehicle_B_mV,station_C_mV,vehicle_C_mV,station_neg_mV,vehicle_neg_mV,station_high_us,vehicle_high_us,station_period_us,vehicle_period_us,vehicle_idle_at_1p19ms,pwm_and_dc_valid,screen\n");
    let mut time_data=String::from("case,side,level,before_V,pulse_peak_V,rise_10_90_us,fall_90_10_us,edge_delay_us,first_valid_sample_us,last_valid_sample_us,all_valid_21_to_27_us\n");
    let mut valid = 0;
    let mut errors = Vec::new();
    for (name, cfg, required) in cases.iter() {
        let v = scratch
            .run(&cfg.render(), 11)
            .map_err(|e| format!("{name}: {e}"))?;
        assert!(v.last().unwrap()[0] >= 0.009599);
        let a = measure(&v, 0, cfg.vs);
        let b = measure(&v, 1, cfg.ve);
        deviations::timing(&mut time_data, name, &v, [cfg.vs, cfg.ve])?;
        let stable = a.ok && b.ok;
        let result = stable && a.recovers && b.recovers;
        if required.is_some_and(|x| x != result) {
            errors.push(format!("{name} got {a:?} / {b:?}"));
        }
        if result {
            valid += 1
        }
        writeln!(
            results,
            "{name},{},{},{},{},{},{},{},{},{},{},{},{},{:.3},{:.3},{:.3},{:.3},{},{},{}",
            cfg.cap,
            cfg.pos,
            cfg.neg,
            cfg.ron,
            cfg.temp,
            calibrated(nearest(&v, 165.)[3], cfg.vs),
            a.b,
            b.b,
            a.c,
            b.c,
            a.negative,
            b.negative,
            a.duty_us,
            b.duty_us,
            a.period,
            b.period,
            b.recovers,
            stable,
            if result { "WITHIN" } else { "BLOCK" }
        )?;
        if ["nominal", "cext-15n", "diode-bypass", "cp-short"].contains(&name.as_str()) {
            let mut samples=String::from("us,se_cp_V,ev_cp_V,se_adc_V,ev_adc_V,se_edge_V,ev_edge_V,drive_V,gp16_V,ev_b_gate_V,ev_c_gate_V\n");
            for t in 0..=38400 {
                if t % 16 != 0
                    && !(1990 * 4..=2080 * 4).contains(&t)
                    && !(4990 * 4..=5100 * 4).contains(&t)
                {
                    continue;
                }
                let us = t as f64 * 0.25;
                let r = nearest(&v, us);
                write!(samples, "{:.4}", r[0] * 1e6)?;
                for x in &r[1..] {
                    write!(samples, ",{x:.6}")?;
                }
                samples.push('\n');
            }
            fs::write(out.join(format!("wave-{name}.csv")), samples)?;
        }
    }
    fs::write(out.join("cp-timing.csv"), time_data)?;
    fs::write(out.join("cp-sweep.csv"), results.replace("-99999", "NA"))?;
    println!(
        "ngspice paired CP: {} cases, {} within full screen, {} block or stress",
        cases.len(),
        valid,
        cases.len() - valid
    );
    if !errors.is_empty() {
        return Err(errors.join("\n").into());
    }
    Ok(())
}

fn aux(out: &Path, scratch: &Sandbox) -> R<()> {
    const AUX: &str = include_str!("../circuits/aux-lv.cir");
    let mut pp =
        String::from("harness,resistance_ohm,rail_V,pp_V,adc_V,decoded_mV,classification\n");
    let mut j5 = String::from("ms,phase,test1_mA,test2_mA,drop1_V,drop2_V,led1_mA,led2_mA\n");
    let mut n = 0;
    for (h, code, result) in [
        (Harness::Ccs1, 150, Proximity::LatchReleased),
        (Harness::Ccs1, 480, Proximity::LatchPressed),
        (Harness::Ccs1, 0, Proximity::Open),
        (Harness::Ccs1, -1, Proximity::Invalid),
        (Harness::Ccs2, 0, Proximity::Open),
        (Harness::Ccs2, -1, Proximity::Invalid),
        (Harness::Ccs2, 100, Proximity::CodeOhms(100)),
        (Harness::Ccs2, 220, Proximity::CodeOhms(220)),
        (Harness::Ccs2, 680, Proximity::CodeOhms(680)),
        (Harness::Ccs2, 1500, Proximity::CodeOhms(1500)),
    ] {
        for rail in [5., 4.8, 5.2] {
            let r = match code {
                0 => 1e10,
                -1 => 0.2,
                x => x as f64,
            };
            let (sh, monitor) = if h == Harness::Ccs1 {
                (2700., 250000.)
            } else {
                (1e10, 1e10)
            };
            let st = AUX.replace(
                ".param VF=5 F3=3.3 H1SH=2700 LOAD1=150 SCAN=250k",
                &format!(".param VF={rail} F3=3.3 H1SH={sh} LOAD1={r} SCAN={monitor}"),
            );
            assert_ne!(st, AUX);
            let v = scratch.run(&st, 12)?;
            let read = nearest(&v, 4000.);
            let vref = (read[3] * 2000.).round() as u32;
            let pp_mv = pilot_b1_sense::pp_mv((read[2] * 4095. / 3.3).round() as u16, 3300)
                .ok_or("PP clipped")?;
            let got = proximity(Side::Evcc, h, pp_mv, vref);
            assert_eq!(
                result, got,
                "PP {h:?} load {code} at {rail} V, read {pp_mv}"
            );
            writeln!(
                pp,
                "{h:?},{code},{rail},{:.6},{:.6},{pp_mv},{got:?}",
                read[1], read[2]
            )?;
            for (ms, phase, mask) in [
                (4, "boot", 0),
                (22, "out1", 1),
                (34, "both", 3),
                (47, "out2", 2),
                (70, "idle", 0),
            ] {
                let a = nearest(&v, ms as f64 * 1000.);
                for i in 0..=1 {
                    let ma = -1e3 * a[6 + i];
                    let led = 1e3 * a[10 + i];
                    if mask & (1 << i) != 0 {
                        assert!((2.0..=5.0).contains(&ma) && (1.0..=10.0).contains(&led));
                    } else {
                        assert!(ma.abs() <= 0.00105 && led.abs() < 0.0001);
                    }
                }
                if n == 0 {
                    writeln!(
                        j5,
                        "{ms},{phase},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6}",
                        -1e3 * a[6],
                        -1e3 * a[7],
                        a[8],
                        a[9],
                        1e3 * a[10],
                        1e3 * a[11]
                    )?;
                }
            }
            n += 1;
        }
    }
    fs::write(out.join("pp-sweep.csv"), pp)?;
    fs::write(out.join("lv-fixture.csv"), j5)?;
    println!("ngspice PP: {n} fixture points matched; two LV signal contacts: 5 combinations each. Model only.");
    Ok(())
}
mod deviations;
mod extended;
mod power;
#[path = "proximity.rs"]
mod pp_study;
fn main() -> R<()> {
    let path = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("usage: pilot-b1-bench OUTPUT_DIRECTORY"))?;
    if env::args_os().nth(2).is_some_and(|x| x == "--extended-cp") {
        fs::create_dir(&path)?;
        return extended::check(&path, false);
    }
    if env::args_os()
        .nth(2)
        .is_some_and(|x| x == "--extended-distribution")
    {
        fs::create_dir(&path)?;
        return extended::check(&path, true);
    }
    if env::args_os()
        .nth(2)
        .is_some_and(|x| x == "--extended-power")
    {
        fs::create_dir(&path)?;
        return power::study::study(&path);
    }
    if env::args_os()
        .nth(2)
        .is_some_and(|x| x == "--extended-sense")
    {
        fs::create_dir(&path)?;
        pp_study::review(&path)?;
        return deviations::extended(&path);
    }
    fs::create_dir_all(&path)?;
    power::evaluate(&path)?;
    deviations::analyze(&path)?;
    if env::args_os().nth(2).is_some_and(|x| x == "--dc-only") {
        return Ok(());
    }
    let work = Sandbox::create()?;
    aux(&path, &work)?;
    pairs(&path, &work)?;
    Ok(())
}
