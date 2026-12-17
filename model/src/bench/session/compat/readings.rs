//! A second projection of the same normal calls with nonzero simulated
//! measurement variation. No physical signal or external trace.
use super::*;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
const EXPECT: &str = include_str!("../../../../tests/vectors/readings-b94eac9.csv");

pub fn reading_study() -> Result<String> {
    let mut table=String::from("profile,wave,case,turns,changed_voltage_fields,documents,reason,application_ms,first_precharge_dV,first_demand_dV,last_welding_mV,virtual_mWh,physical_release\n");
    let mut totals = (0, 0, 0, 0);
    let mut expected = EXPECT.lines().skip(1);
    for wave in [Wave::Quarter, Wave::Half, Wave::Upper, Wave::Cycle] {
        for example in Example::ALL {
            let row = expected.next().context("missing measurement projection")?;
            for standard in Standard::ALL {
                let observation = pair_with_readings(standard, example, NORMAL_DELAY, (1, 1), wave)
                    .with_context(|| format!("reading {standard:?} {wave:?} {example:?}"))?;
                let r = observation.run;
                let base = upstream::reference(example)?;
                ensure!(observation.final_outputs_off && base.reason == r.reason && r.released);
                ensure!(base.actions == r.actions && base.turns.len() == r.turns.len());
                ensure!(base.final_half_pct == r.final_half_pct && base.elapsed_ms == r.elapsed_ms);
                let mut changed = 0;
                for (a, b) in r.turns.iter().zip(&base.turns) {
                    let mut v = a.clone();
                    v.indicated_dv = b.indicated_dv;
                    ensure!(&v == b, "non-voltage decision changed");
                    changed += usize::from(a.indicated_dv != b.indicated_dv);
                }
                let turns: Vec<_> = r
                    .turns
                    .iter()
                    .map(|v| {
                        (
                            v.stage,
                            v.request_ms,
                            v.reply_ms,
                            v.processed_ms,
                            v.decision,
                            v.publication,
                            v.indicated_dv,
                            v.indicated_da,
                        )
                    })
                    .collect();
                let n = turns.len();
                let digest = Sha256::digest(serde_json::to_vec(&(
                    turns,
                    r.actions,
                    r.final_half_pct,
                    r.elapsed_ms,
                ))?);
                ensure!(
                    format!("{wave:?},{example:?},{n},{changed},{digest:x}") == row,
                    "reading mismatch {standard:?} {wave:?} {example:?}"
                );
                let first = |stage| {
                    r.turns
                        .iter()
                        .find(|v| v.stage == stage)
                        .and_then(|v| v.indicated_dv)
                        .map(|v| v.to_string())
                        .unwrap_or_default()
                };
                let residual = observation
                    .last_welding_mv
                    .map(|mv| mv.to_string())
                    .unwrap_or_default();
                let energy = observation.integrated_mwh;
                let docs = observation.documents;
                ensure!(docs == 2 * n);
                ensure!(
                    energy
                        == match r.reason {
                            Reason::AccuFull => 2741,
                            Reason::UserRequested => 288,
                            Reason::StationRequested => 268,
                            _ => 0,
                        }
                );
                writeln!(table,"{},{wave:?},{example:?},{n},{changed},{docs},{:?},{},{},{},{residual},{energy},NOT_VERIFIED",
                    standard.slug(),r.reason,r.elapsed_ms,first(Stage::Precharge),first(Stage::Demand))?;
                totals.0 += 1;
                totals.1 += n;
                totals.2 += changed;
                totals.3 += docs;
            }
        }
    }
    ensure!(expected.next().is_none() && totals == (88, 7440, 2366, 14880));
    Ok(table)
}
#[test]
fn variation_preserves_decisions_and_virtual_energy() {
    let table = reading_study().unwrap();
    assert_eq!(table.lines().count(), 89);
    for ending in [
        ",230700,2741,NOT_VERIFIED",
        ",231500,2741,NOT_VERIFIED",
        ",232900,2741,NOT_VERIFIED",
        ",232200,2741,NOT_VERIFIED",
    ] {
        assert_eq!(
            table
                .lines()
                .filter(|line| line.contains(",Demo,") && line.ends_with(ending))
                .count(),
            2
        );
    }
    #[cfg(pilot_reference)]
    crate::bench::reference::verify_count(14880, 88);
}
