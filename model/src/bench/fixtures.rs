//! Cross-check the compiled SPICE checkpoints with the pure Rust pair.
//! Each case is synthetic. PP is used for presence only; it does not certify
//! harness ratings or model cable impedance, pinout, temperature or lock fit.
use super::{fixture_pair, pilot_profiles, Outcome, Standard};
use anyhow::{ensure, Result};
use pilot_b1_sense::{pp_mv, proximity, Harness, Proximity, Side};
use serde::Serialize;
use std::collections::BTreeSet;

const PP: &str = include_str!("../../../reports/circuits/pp-sweep.csv");
const RAILS: &str = include_str!("../../../reports/circuits/power.csv");
const PD: &str = include_str!("../../../reports/circuits/pd-expectations.csv");

#[derive(Debug, Clone, Serialize, Copy, PartialEq, Eq)]
pub enum FixtureEnd {
    NoPresence,
    PilotBlocked,
    StoppedNormally,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixtureResult {
    pub standard: Standard,
    pub circuit: &'static str,
    pub harness: &'static str,
    pub pp_case: i32,
    pub rail_mv: u32,
    pub classification: &'static str,
    pub end: FixtureEnd,
    pub delivered_frames: usize,
    pub total_mwh: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BenchPower {
    pub ev_source: &'static str,
    pub se_source: &'static str,
    pub ev_rail: &'static str,
    pub se_rail: &'static str,
    pub two_matches: bool,
    pub two_rails_within: bool,
}

/// Pair the *existing* project screens as independent preconditions. This does
/// not simulate PD negotiation or infer a regulator transient from a DC result.
pub fn power_crosscheck() -> Result<Vec<BenchPower>> {
    let mut pd = Vec::new();
    let mut ev = Vec::new();
    let mut se = Vec::new();
    for row in PD.lines().skip(1) {
        let c = row.split(',').collect::<Vec<_>>();
        ensure!(c.len() == 2);
        let ok = match c[0] {
            "9V-3A" | "9V-and-higher" => true,
            "5V-only" | "weak-9V" | "missing-9V" => false,
            _ => anyhow::bail!("unknown power source"),
        };
        ensure!(c[1] == if ok { "MATCH" } else { "NO_MATCH" });
        pd.push((c[0], ok));
    }
    for row in RAILS.lines().skip(1) {
        let c = row.split(',').collect::<Vec<_>>();
        ensure!(c.len() == 16);
        let ok = match c[1] {
            "nominal" | "steady-low" | "steady-high" => true,
            "stress-cable" | "stress-load" => false,
            _ => anyhow::bail!("unknown load case"),
        };
        ensure!(c[15] == if ok { "WITHIN" } else { "BLOCK" });
        let list = match c[0] {
            "EVCC" => &mut ev,
            "SECC" => &mut se,
            _ => anyhow::bail!("unknown role"),
        };
        list.push((c[1], ok));
    }
    for set in [&pd, &ev, &se] {
        ensure!(set.len() == 5 && set.iter().collect::<BTreeSet<_>>().len() == 5);
    }
    let mut results = Vec::new();
    for &(ev_source, a) in &pd {
        for &(se_source, b) in &pd {
            for &(ev_rail, c) in &ev {
                for &(se_rail, d) in &se {
                    results.push(BenchPower {
                        ev_source,
                        se_source,
                        ev_rail,
                        se_rail,
                        two_matches: a && b,
                        two_rails_within: c && d,
                    });
                }
            }
        }
    }
    Ok(results)
}

/// 30 PP observations x 24 paired CP checkpoints x two application profiles.
/// An absent or indeterminate PP makes the run ineligible even before CP.
/// Rows that pass PP exercise the actual paired engine, including CP refusal.
pub fn fixture_crosscheck() -> Result<Vec<FixtureResult>> {
    let mut rows = Vec::new();
    let mut keys = BTreeSet::new();
    for line in PP.lines().skip(1) {
        let c = line.split(',').collect::<Vec<_>>();
        ensure!(c.len() == 7);
        let harness = c[0];
        let kind = match harness {
            "Ccs1" => Harness::Ccs1,
            "Ccs2" => Harness::Ccs2,
            _ => anyhow::bail!("unknown harness"),
        };
        let pp_case = c[1].parse::<i32>()?;
        let rail_mv = (c[2].parse::<f64>()? * 1000.).round() as u32;
        ensure!(matches!(rail_mv, 4800 | 5000 | 5200) && keys.insert((harness, pp_case, rail_mv)));
        let raw = (c[4].parse::<f64>()? * 4095. / 3.3).round() as u16;
        let mv = c[5].parse::<u32>()?;
        // Voltages in the CSV are rounded to six decimals.
        ensure!(pp_mv(raw, 3300).is_some_and(|m| m.abs_diff(mv) <= 2));
        let got = proximity(Side::Evcc, kind, mv, rail_mv);
        let expected = match (kind, pp_case) {
            (_, 0) => Proximity::Open,
            (_, -1) => Proximity::Invalid,
            (Harness::Ccs1, 150) => Proximity::LatchReleased,
            (Harness::Ccs1, 480) => Proximity::LatchPressed,
            (Harness::Ccs2, 100 | 220 | 680 | 1500) => Proximity::CodeOhms(pp_case as u16),
            _ => anyhow::bail!("unexpected PP fixture"),
        };
        ensure!(
            got == expected && format!("{got:?}") == c[6],
            "incorrect PP classification"
        );
        ensure!(proximity(Side::Secc, kind, mv, rail_mv) == Proximity::Invalid);
        let present = matches!(got, Proximity::LatchReleased | Proximity::CodeOhms(_));
        for standard in Standard::ALL {
            for (idx, circuit) in pilot_profiles().enumerate() {
                let (end, delivered_frames, total_mwh) = if present {
                    let r = fixture_pair(standard, idx)?;
                    ensure!(r.power_off && r.pilot_final == "A" && r.circuit == circuit);
                    let end = match r.outcome {
                        Outcome::Completed => FixtureEnd::StoppedNormally,
                        Outcome::PilotOutOfRange => FixtureEnd::PilotBlocked,
                        _ => anyhow::bail!("unhandled result for {circuit}"),
                    };
                    (end, r.v2g_frames, r.total_mwh)
                } else {
                    (FixtureEnd::NoPresence, 0, 0)
                };
                rows.push(FixtureResult {
                    standard,
                    circuit,
                    harness,
                    pp_case,
                    rail_mv,
                    classification: c[6],
                    end,
                    delivered_frames,
                    total_mwh,
                });
            }
        }
    }
    ensure!(keys.len() == 30 && rows.len() == 1440);
    Ok(rows)
}
