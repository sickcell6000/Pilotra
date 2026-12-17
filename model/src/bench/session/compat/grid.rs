//! Fixed timing survey. No input file, socket, device or clock source.
//! Values from the frozen survey are consulted only *after* an independent
//! paired run. "--full" repeats the survey. Fast reports label it as frozen.
use super::*;
use sha2::{Digest, Sha256};
use Stage::{Demand, Stop};
const MATRIX: &str = include_str!("../../../../tests/vectors/pacing-b94eac9.csv");

#[derive(Serialize)]
pub struct TimingCell {
    go: u64,
    back: u64,
    case: Example,
    turns: usize,
    demands: usize,
    late: usize,
    elapsed: u64,
    extra: u64,
    ideal_ms: u64,
    reason: &'static str,
    stop_half: u8,
    energy_mwh: i64,
    documents: usize,
}
fn verify_run(case: &TimingCell, row: &[&str], rec: MatchedRun) -> Result<()> {
    let run = rec.run;
    ensure!(rec.final_outputs_off && run.released);
    ensure!(rec.ordinary_shutdown == run.session_stop_completed);
    ensure!(rec.last_welding_mv == run.session_stop_completed.then_some(230000));
    ensure!(
        rec.ordinary_shutdown == matches!(run.reason, Reason::AccuFull | Reason::UserRequested)
    );
    // Independent integration of the synthetic 230 V, 10 A plateau. Current
    // rises one hardware tick after servicing demand #1. A station stop
    // becomes visible on the next hardware tick, even with a slow return leg.
    if let Some(first) = run.turns.iter().find(|v| v.stage == Demand) {
        let last = run
            .turns
            .iter()
            .find(|v| v.stage == Stop || v.decision == Decision::Shutdown)
            .context("no stop event")?;
        let end = if last.stage == Stop {
            last.reply_ms - NORMAL_DELAY.div_ceil(TICK) * TICK
        } else {
            last.reply_ms + TICK
        };
        let active = end
            .checked_sub(first.reply_ms + TICK)
            .context("negative interval")?;
        ensure!(rec.integrated_mwh == ((active * 2300 + 1800) / 3600) as i64);
    } else {
        ensure!(rec.integrated_mwh == 0);
    }
    let turns: Vec<_> = run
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
    ensure!(rec.documents == case.documents && rec.integrated_mwh == case.energy_mwh);
    ensure!(turns.len() == case.turns && run.actions.len() == row[4].parse::<usize>()?);
    ensure!(run.elapsed_ms == case.elapsed && run.final_half_pct == row[5].parse::<u8>()?);
    ensure!(run.turns.iter().filter(|v| v.stage == Demand).count() == case.demands);
    ensure!(
        format!("{:?}", run.reason) == case.reason && run.soc_at_stop_half_pct == case.stop_half
    );
    if case.late > 0 {
        ensure!(case.case == Example::WaitForInletExpired && case.late == 1);
    }
    if case.case == Example::WaitForInletExpired {
        ensure!(rec.unsent_on_timeout + case.late == 1);
    }
    if let Some(closed) = run.actions.iter().find(|x| x.1 == "ClosureConfirmed") {
        let ready = run
            .actions
            .iter()
            .find(|x| x.1 == "InletReady")
            .context("no readiness")?;
        ensure!(closed.0 - ready.0 == 11 * TICK + case.extra);
    } else {
        ensure!(!run.votes.contains_key(&Stage::Start) && case.extra == 0);
    }
    let digest = Sha256::digest(serde_json::to_vec(&(
        turns,
        run.actions,
        run.final_half_pct,
        run.elapsed_ms,
    ))?);
    ensure!(
        format!("{digest:x}") == row[7],
        "observed timing or action differs"
    );
    #[cfg(all(test, pilot_reference))]
    println!(
        "PACE,{},{},{},{:?},{},{},{},{},{}",
        rec.standard.slug(),
        case.go,
        case.back,
        case.case,
        case.turns,
        rec.documents,
        rec.integrated_mwh,
        case.extra,
        case.elapsed
    );
    Ok(())
}

pub fn timing_matrix(replay: bool) -> Result<(&'static str, Vec<TimingCell>)> {
    let mut rows = MATRIX.lines().skip(1);
    let mut cells = Vec::with_capacity(1584);
    let mut counts = (0, 0, 0, 0, 0);
    for go in 1..=12 {
        for back in 1..=12 {
            for case in Example::ALL {
                let f: Vec<_> = rows
                    .next()
                    .context("missing timing row")?
                    .split(',')
                    .collect();
                ensure!(
                    f.len() == 19
                        && f[0].parse::<u64>()? == go
                        && f[1].parse::<u64>()? == back
                        && f[2] == format!("{case:?}")
                );
                let extra = f[8].parse::<u64>()?;
                ensure!(matches!(extra, 0 | 30) && (f[3..8] == f[9..14]) == (extra == 0));
                let documents = f[14].parse::<usize>()?;
                let turns = f[3].parse::<usize>()?;
                ensure!(documents.is_multiple_of(2) && documents / 2 >= turns);
                let cell = TimingCell {
                    go,
                    back,
                    case,
                    turns,
                    documents,
                    extra,
                    late: documents / 2 - turns,
                    elapsed: f[6].parse()?,
                    ideal_ms: f[12].parse()?,
                    energy_mwh: f[15].parse()?,
                    demands: f[16].parse()?,
                    reason: f[17],
                    stop_half: f[18].parse()?,
                };
                if replay {
                    for profile in Standard::ALL {
                        pair_at(profile, case, NORMAL_DELAY, (go, back))
                            .and_then(|run| verify_run(&cell, &f, run))
                            .with_context(|| format!("{profile:?} {case:?} {go}+{back}"))?;
                    }
                }
                counts.0 += 2 * turns;
                counts.1 += 2 * f[4].parse::<usize>()?;
                counts.2 += 2 * usize::from(extra > 0);
                counts.3 += 2 * cell.late;
                counts.4 += 2 * documents;
                cells.push(cell);
            }
        }
    }
    ensure!(rows.next().is_none() && counts == (214966, 24234, 30, 72, 430076));
    Ok((MATRIX, cells))
}
