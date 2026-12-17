//! Synthetic tolerance sweeps for the unpowered bench design.
//! No field measurements or compliance verdict. Magnitudes are explicit hypotheses.
use crate::{cp_mv, negative_valid, pilot, Path, Pilot, R};
use std::{fmt::Write as _, fs};

#[derive(Clone, Copy)]
struct Bounds {
    low: f64,
    high: f64,
}
impl Bounds {
    const fn new() -> Self {
        Self {
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
        }
    }
    fn take(&mut self, x: f64) {
        self.low = self.low.min(x);
        self.high = self.high.max(x);
    }
}
fn extreme(mask: u32, index: u32) -> f64 {
    if mask & (1 << index) == 0 {
        -1.
    } else {
        1.
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Level {
    A,
    B,
    C,
    Negative,
}
impl Level {
    fn valid(self, v: i32) -> bool {
        match self {
            Level::A => pilot(v) == Pilot::A,
            Level::B => pilot(v) == Pilot::B,
            Level::C => pilot(v) == Pilot::C,
            Level::Negative => negative_valid(v),
        }
    }
}
fn sweep(path: &Path) -> R<()> {
    samples(
        path,
        "cp-calibration.csv",
        &[
            ("fixed_3300".into(), None, 4.),
            ("measured_pm5mV".into(), Some(5.), 4.),
            ("exact_references".into(), Some(0.), 4.),
        ],
    )
}
pub(crate) fn extended(path: &Path) -> R<()> {
    let mut trials = Vec::new();
    for codes in [4., 8., 16.] {
        for mv in [
            None,
            Some(0.),
            Some(5.),
            Some(10.),
            Some(20.),
            Some(30.),
            Some(40.),
            Some(50.),
        ] {
            let name = mv.map_or_else(
                || format!("fixed_adc{codes}"),
                |r| format!("measured_pm{r}mV_adc{codes}"),
            );
            trials.push((name, mv, codes));
        }
    }
    samples(path, "cp-error-grid.csv", &trials)
}
fn samples(path: &Path, file: &str, trials: &[(String, Option<f64>, f64)]) -> R<()> {
    let mut table=String::from("state,calibration,count,physical_min_mV,physical_max_mV,read_min_mV,read_max_mV,min_error_mV,max_error_mV,clipped_or_unreadable,physical_outside_count,read_outside_count\n");
    for level in [Level::A, Level::B, Level::C, Level::Negative] {
        let n = 1 << 15;
        for (cal, accuracy, codes) in trials {
            let mut actual = Bounds::new();
            let mut measured = Bounds::new();
            let mut err = Bounds::new();
            let mut noval = 0;
            let mut out = 0;
            let mut phys = 0;
            for i in 0..n {
                let pm = |ix| extreme(i, ix);
                let tol = |ix| 1. + pm(ix) * 0.001;
                let mut source = 12. + 0.35 * pm(0);
                if level == Level::Negative {
                    source = -source;
                }
                // R42/R43 total tolerance. 8..48 ohm equivalent U7 output,
                // 0.5 ohm aggregate signal path when the second board is present.
                let plug = level != Level::A;
                let rout = 998. * tol(1) + 28. + 20. * pm(2) + if plug { 0.5 } else { 0. };
                let v3 = 3300. + 100. * pm(3);
                let v3peer = 3300. + 100. * pm(4);
                let rtop = 150000. * tol(5);
                let rup = 33000. * tol(6);
                let rdn = 39000. * tol(7);
                let req = 1. / (1. / rup + 1. / rdn);
                let vth = v3 * rdn / (rdn + rup);
                let mut conductance = 1. / rout + 1. / (rtop + req);
                let mut current = source * 1000. / rout + vth / (rtop + req);
                if plug {
                    // Nominal second sensing network and R81 form the other load.
                    let rpeer = 150000. + 33000. * 39000. / 72000.;
                    current += v3peer * 39. / 72. / rpeer;
                    conductance += 1. / rpeer + 1. / 330000.;
                }
                if matches!(level, Level::B | Level::C) {
                    let mut load = 1. / (2740. * tol(8) + 0.08);
                    if level == Level::C {
                        load += 1. / (1300. * tol(8) + 0.08);
                    }
                    conductance += load;
                    current += load * (650. + 150. * pm(9));
                }
                let cp = current / conductance;
                let raw = (cp / rtop + v3 / rup) / (1. / rtop + 1. / rup + 1. / rdn);
                let offset = pm(10) * 2.;
                let adc_ref = v3 - (10. + 10. * pm(11));
                // Baseline +/-4 codes, extended sensitivity uses a separate grid.
                let code = (((raw + offset) * 4095. / adc_ref).round() + codes * pm(12))
                    .clamp(0., 4095.) as u16;
                let (ref_mv, bias_mv) = match accuracy {
                    None => (3300., 3300.),
                    Some(mv) => (adc_ref + mv * pm(13), v3 + mv * pm(14)),
                };
                actual.take(cp);
                if !level.valid(cp.round() as i32) {
                    phys += 1;
                }
                if let Some(v) = cp_mv(code, ref_mv as u16, bias_mv as u16) {
                    measured.take(v as f64);
                    err.take(v as f64 - cp);
                    if !level.valid(v) {
                        out += 1;
                    }
                } else {
                    noval += 1;
                }
            }
            assert_eq!(noval, 0);
            writeln!(
                table,
                "{level:?},{cal},{n},{:.2},{:.2},{:.0},{:.0},{:.2},{:.2},{noval},{phys},{out}",
                actual.low, actual.high, measured.low, measured.high, err.low, err.high
            )?;
        }
    }
    fs::write(path.join(file), table)?;
    Ok(())
}
pub fn analyze(out: &Path) -> R<()> {
    sweep(out)?;
    Ok(())
}
// Linear interpolation of 10/90% crossings relative to the last settled CP
// and the largest value observed in this pulse. For internal comparison only.
pub fn timing(text: &mut String, id: &str, v: &[Vec<f64>], supply: [f64; 2]) -> R<()> {
    for (w, rail) in supply.into_iter().enumerate() {
        let scope = if w == 0 { "SECC" } else { "EVCC" };
        for (start, level) in [(2000., Level::B), (5000., Level::C)] {
            let from = v.partition_point(|r| r[0] * 1e6 < start - 10.);
            let to = v.partition_point(|r| r[0] * 1e6 < start + 125.);
            let pulse = &v[from..to];
            let col = w + 1;
            let peak = pulse
                .iter()
                .map(|r| r[col])
                .fold(f64::NEG_INFINITY, f64::max);
            let pre = pulse[0][col];
            if peak - pre < 2. || !pre.is_finite() {
                continue;
            }
            let crossing = |k: usize, th: f64, up: bool| {
                let pair = pulse.windows(2).find(|x| {
                    if up {
                        x[0][k] < th && x[1][k] >= th
                    } else {
                        x[0][k] > th && x[1][k] <= th
                    }
                })?;
                let (a, b) = (&pair[0], &pair[1]);
                Some((a[0] + (th - a[k]) * (b[0] - a[0]) / (b[k] - a[k])) * 1e6)
            };
            let p10 = pre + (peak - pre) * 0.1;
            let p90 = pre + (peak - pre) * 0.9;
            let span = |a: Option<f64>, b: Option<f64>| match (a, b) {
                (Some(x), Some(y)) if y > x => format!("{:.3}", y - x),
                _ => "NA".into(),
            };
            let rise = span(crossing(col, p10, true), crossing(col, p90, true));
            let fall = span(crossing(col, p90, false), crossing(col, p10, false));
            let Some(edge) = crossing(w + 5, rail / 2., true) else {
                writeln!(
                    text,
                    "{id},{scope},{level:?},{pre:.4},{peak:.4},{rise},{fall},NA,NA,NA,false"
                )?;
                continue;
            };
            let mut times = Vec::new();
            let mut jitter = true;
            for n in 0..=100 {
                let delay = n as f64 * 0.5;
                let hi = crate::calibrated(crate::nearest(v, edge + delay)[w + 3], rail);
                if level.valid(hi) {
                    times.push(delay);
                } else if (21.0..=27.0).contains(&delay) {
                    jitter = false;
                }
            }
            let time = |q: Option<&f64>| q.map_or_else(|| "NA".to_string(), |x| format!("{x:.1}"));
            writeln!(
                text,
                "{id},{scope},{level:?},{pre:.4},{peak:.4},{rise},{fall},{:.3},{},{},{jitter}",
                edge - start,
                time(times.first()),
                time(times.last())
            )?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn minmax() {
        let mut q = Bounds::new();
        for v in [1., -3., 4., 2.] {
            q.take(v)
        }
        assert_eq!((q.low, q.high), (-3., 4.))
    }
    #[test]
    fn readings_out_of_window_are_invalid() {
        for l in [Level::A, Level::B, Level::C, Level::Negative] {
            assert!(!l.valid(0));
            assert!(!l.valid(7200))
        }
        assert!(!Level::B.valid(6000));
        assert!(Level::Negative.valid(-12000))
    }
}
