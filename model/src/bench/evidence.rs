//! Immutable, low-voltage SPICE observations. These are discrete checkpoints,
//! not a continuous electrical model or measured board data.
use anyhow::{ensure, Context, Result};
use pilot_b1_sense::{negative_valid, pilot, pwm_valid, Pilot};
const CP: &str = include_str!("../../../reports/circuits/cp-sweep.csv");

#[derive(Clone, Copy, Debug)]
pub(super) struct State {
    pub code: &'static str,
    pub idle: Option<i32>,
    pub b: [Option<i32>; 2],
    pub c: [Option<i32>; 2],
    pub neg: [Option<i32>; 2],
    pub after: bool,
    pub allowed: bool,
    pub width: [f64; 2],
    pub period: [f64; 2],
}
impl State {
    fn levels(self) -> bool {
        self.idle.is_some_and(|v| pilot(v) == Pilot::A)
            && (0..2).all(|i| {
                self.b[i].is_some_and(|v| pilot(v) == Pilot::B)
                    && self.c[i].is_some_and(|v| pilot(v) == Pilot::C)
                    && self.neg[i].is_some_and(negative_valid)
                    && pwm_valid(self.period[i].round() as u32, self.width[i].round() as u32)
            })
    }
    pub fn acceptance(self) -> bool {
        self.allowed && self.levels() && self.after
    }
    pub fn describe(self, is_c: bool) -> String {
        let v = if is_c { self.c } else { self.b };
        let f = |x: Option<i32>| {
            x.map_or_else(|| "n/a".into(), |m| format!("{:.3}", f64::from(m) / 1000.))
        };
        format!(
            "{} · EVCC {} V / SECC {} V · 5% command · circuit model",
            self.code,
            f(v[1]),
            f(v[0])
        )
    }
}
pub(super) fn parse(index: usize) -> Result<State> {
    let row = CP
        .lines()
        .skip(1)
        .nth(index)
        .context("no circuit fixture")?;
    let c: Vec<&str> = row.split(',').collect();
    ensure!(c.len() == 20, "unexpected circuit input");
    let mv = |i: usize| {
        if c[i] == "NA" {
            Ok(None)
        } else {
            c[i].parse::<i32>().map(Some)
        }
    };
    let s = State {
        code: c[0],
        idle: mv(6)?,
        b: [mv(7)?, mv(8)?],
        c: [mv(9)?, mv(10)?],
        neg: [mv(11)?, mv(12)?],
        after: c[17].parse()?,
        allowed: c[18].parse()?,
        width: [c[13].parse()?, c[14].parse()?],
        period: [c[15].parse()?, c[16].parse()?],
    };
    ensure!(s
        .width
        .iter()
        .chain(s.period.iter())
        .all(|x| x.is_finite() && *x >= 0.));
    ensure!(matches!(c[19], "BLOCK" | "WITHIN"));
    // The spreadsheet verdict is an expectation only. A discrepancy must
    // fail the regression, even if the spreadsheet says to block.
    ensure!(
        s.acceptance() == (c[19] == "WITHIN"),
        "fixture {} no longer agrees with software",
        s.code
    );
    Ok(s)
}
pub(super) fn reference(heavy: bool) -> Result<State> {
    let id = if heavy { "cext-20n" } else { "nominal" };
    let idx = CP
        .lines()
        .skip(1)
        .position(|q| q.split(',').next() == Some(id))
        .context("missing circuit reference")?;
    parse(idx)
}
pub fn pilot_profiles() -> impl Iterator<Item = &'static str> {
    CP.lines().skip(1).filter_map(|s| s.split(',').next())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_validated_profiles() {
        let q = pilot_profiles().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(q.len(), 24);
        assert!(parse(q.len()).is_err());
        let ok = (0..q.len())
            .filter(|i| parse(*i).unwrap().acceptance())
            .count();
        assert_eq!(ok, 12);
        assert!(reference(false).unwrap().acceptance());
        assert!(!reference(true).unwrap().acceptance());
    }
}
