//! Fixed local benchmark. Optional full timing sweep and new output folder.
//! No external transport, code loader, packet export, driver or device.
use anyhow::{ensure, Context, Result};
use pilot_b1_model::bench::{
    boot::{boot_study, BootStudy},
    compatible_pairs, reading_study, timing_matrix,
    upstream::{Decision, Example, Reason, Stage},
    MatchedRun, Standard,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fmt::Write as _,
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const EXPECTED: &str = include_str!("../../tests/vectors/decisions-b94eac9.json");
const VIEW: &str = include_str!("../../view/parity.html");
const SOURCE: &str = "b94eac949cf80cbb359a5b02eb33b30b16479c9e";
#[derive(Debug, Default)]
struct Check {
    completed: usize,
    protected: usize,
    exchanges: usize,
    documents: usize,
    actions: usize,
    samples: usize,
    checked_meters: usize,
    unresolved: usize,
}
fn hash(v: &[u8]) -> String {
    format!("{:x}", Sha256::digest(v))
}
fn optional(v: Option<impl ToString>) -> String {
    v.map_or_else(String::new, |q| q.to_string())
}

// A second arithmetic path uses demand instants from the exported observations.
// The demo has one current-tick lag, then constant current until the station
// processes Stop or its shutdown becomes visible on the virtual next tick.
fn integral(r: &MatchedRun) -> Result<i64> {
    let mut series = r.run.turns.iter().filter(|v| v.stage == Stage::Demand);
    let Some(first) = series.next() else {
        return Ok(0);
    };
    ensure!(first.indicated_da == Some(0));
    let flow_begin = first.reply_ms + 30;
    let mut voltage = 0;
    let mut amps = 0;
    for q in series {
        let v = u64::from(q.indicated_dv.context("absent meter")?);
        let a = u64::from(q.indicated_da.context("absent current")?);
        ensure!(a == 100 && v == 2300);
        voltage = v;
        amps = a;
    }
    let last = r
        .run
        .turns
        .iter()
        .find(|t| t.decision == Decision::Shutdown || t.stage == Stage::Stop)
        .context("no stop event")?;
    // dV * dA * millisecond / 360000 -> mWh
    let until = if last.decision == Decision::Shutdown {
        last.processed_ms
    } else {
        last.request_ms + 30
    };
    ensure!(until >= flow_begin);
    Ok(((until - flow_begin) * voltage * amps + 180000).div_euclid(360000) as i64)
}
fn validate(runs: &[MatchedRun], boot: &BootStudy, source: &[Value]) -> Result<Check> {
    ensure!(runs.len() == 22 && source.len() == 11);
    let mut stats = Check::default();
    for (i, row) in runs.iter().enumerate() {
        let (std, k) = (Standard::ALL[i / source.len()], i % source.len());
        let run = &row.run;
        let src = &source[k];
        ensure!(
            row.standard == std
                && run.example == Example::ALL[k]
                && src["example"] == json!(run.example)
        );
        ensure!(run.released && row.final_outputs_off && row.stream_reads > row.documents);
        ensure!(run.elapsed_ms == src["ms"] && src["soc_end"] == run.final_half_pct);
        ensure!(src["actions"] == json!(run.actions));
        ensure!(run.turns.len() == src["turns"].as_array().context("expected turns")?.len());
        ensure!(
            row.documents == 2 * run.turns.len()
                && row.secondary_decodes
                    == if std == Standard::Din {
                        2
                    } else {
                        row.documents
                    }
        );
        ensure!(row.unsent_on_timeout == usize::from(run.example == Example::WaitForInletExpired));
        ensure!(
            integral(row)? == row.integrated_mwh,
            "independent meter disagreement"
        );
        stats.checked_meters += 1;
        for (n, v) in run.turns.iter().enumerate() {
            let expected = &src["turns"][n];
            ensure!(
                expected
                    == &json!([
                        v.stage,
                        v.request_ms,
                        v.reply_ms,
                        v.processed_ms,
                        v.decision,
                        v.publication,
                        v.indicated_dv,
                        v.indicated_da
                    ]),
                "projection differs at {std:?} {:?} {}",
                run.example,
                n + 1
            );
            ensure!(
                v.request_ms < v.reply_ms
                    && v.reply_ms < v.processed_ms
                    && v.processed_ms <= run.elapsed_ms
            );
            if n > 0 {
                ensure!(run.turns[n - 1].processed_ms <= v.request_ms);
            }
            match v.stage {
                Stage::Precharge => ensure!(v.requested_dv == Some(2300)),
                Stage::Demand => {
                    ensure!(v.requested_dv == Some(2700) && v.requested_da == Some(100));
                    stats.samples += 1;
                }
                _ => {}
            }
            stats.exchanges += 1;
        }
        let tail = run.turns.last().context("empty profile")?;
        ensure!(
            row.ordinary_shutdown == run.session_stop_completed
                && run.session_stop_completed == (tail.stage == Stage::End)
        );
        if run.session_stop_completed {
            ensure!(matches!(
                run.reason,
                Reason::AccuFull | Reason::UserRequested
            ));
            ensure!(row.last_welding_mv == Some(230000));
            stats.unresolved += 1;
            stats.completed += 1;
        } else {
            ensure!(row.last_welding_mv.is_none() && !run.votes.contains_key(&Stage::Stop));
            stats.protected += 1;
        }
        stats.documents += row.documents;
        stats.actions += run.actions.len();
    }
    ensure!(
        (
            stats.completed,
            stats.protected,
            stats.exchanges,
            stats.documents
        ) == (8, 14, 1860, 3720)
    );
    ensure!(boot.admitted + boot.held == boot.input_combinations && boot.input_combinations == 512);
    ensure!(
        boot.cuts.len() == 16
            && boot
                .cuts
                .iter()
                .all(|v| v.updated + v.first_trial + v.previous == v.cuts && v.hold == 0)
    );
    Ok(stats)
}
type Exports = BTreeMap<&'static str, String>;
fn generate(replay: bool) -> Result<Exports> {
    if replay {
        println!("Rechecking all 3168 paired timing cases ...");
    }
    let (matrix, grid) = timing_matrix(replay)?;
    if replay {
        println!("TIMING PASS. 214966 handled exchanges, 72 late, 30 extended feedback waits.");
    } else {
        println!("TIMING SNAPSHOT. Use --full to recompute the 3168 timing cases.");
    }
    let source: Vec<Value> = serde_json::from_str(EXPECTED)?;
    let cases = compatible_pairs()?;
    let boot = boot_study()?;
    let stats = validate(&cases, &boot, &source)?;
    let mut summary=String::from("profile,case,turns,exi,secondary_decodes,reads,link_ms,application_ms,link_to_close_ms,normal_end,reason,stop_half_pct,end_half_pct,virtual_mWh,last_welding_mV,physical_release,virtual_outputs_off,unsent_retry\n");
    let mut turns=String::from("profile,case,index,phase,ask_ms,reply_ms,processed_ms,result,simulated_half_pct,encoded_integer_pct,target_dV,target_dA,present_dV,present_dA\n");
    let mut actions = String::from("profile,case,index,application_ms,label\n");
    for c in &cases {
        let r = &c.run;
        let label = format!("{},{:?}", c.standard.slug(), r.example);
        writeln!(
            summary,
            "{label},{},{},{},{},{},{},{},{},{:?},{},{},{},{},NOT_VERIFIED,{},{}",
            r.turns.len(),
            c.documents,
            c.secondary_decodes,
            c.stream_reads,
            c.link_ms,
            r.elapsed_ms,
            c.finish_ms,
            r.session_stop_completed,
            r.reason,
            r.soc_at_stop_half_pct,
            r.final_half_pct,
            c.integrated_mwh,
            optional(c.last_welding_mv),
            c.final_outputs_off,
            c.unsent_on_timeout
        )?;
        for (idx, t) in r.turns.iter().enumerate() {
            writeln!(
                turns,
                "{label},{},{:?},{},{},{},{:?},{},{},{},{},{},{}",
                idx + 1,
                t.stage,
                t.request_ms,
                t.reply_ms,
                t.processed_ms,
                t.decision,
                optional(t.publication),
                optional(t.publication.map(|x| x / 2)),
                optional(t.requested_dv),
                optional(t.requested_da),
                optional(t.indicated_dv),
                optional(t.indicated_da)
            )?;
        }
        for (idx, (time, action)) in r.actions.iter().enumerate() {
            writeln!(actions, "{label},{},{time},{action}", idx + 1)?;
        }
    }
    let mut resets = String::from(
        "role,bank,transaction,cut_points,previous,pending_first_trial,confirmed,rejected\n",
    );
    for x in &boot.cuts {
        writeln!(
            resets,
            "{},{},{},{},{},{},{},{}",
            x.role, x.direction, x.operation, x.cuts, x.previous, x.first_trial, x.updated, x.hold
        )?;
    }
    let cuts: usize = boot.cuts.iter().map(|t| t.cuts).sum();
    let totals = json!({"normal":stats.completed,"protected":stats.protected,"turns":stats.exchanges,
        "documents":stats.documents,"actions":stats.actions,"demand":stats.samples,
        "meter":stats.checked_meters,"residual_unverified":stats.unresolved,"power_cuts":cuts});
    // Snapshot from the separate low-voltage review. The paired simulator
    // never uses this display-only table for controller decisions.
    let survey: Vec<[Value; 14]> = serde_json::from_str(include_str!("../../view/cp-survey.json"))?;
    ensure!(
        survey.len() == 217
            && survey.iter().all(|r| r.iter().all(Value::is_number)
                && r[2..10].iter().all(|q| q.as_u64().is_some_and(|v| v <= 65)))
    );
    let model = json!({"cpSurvey":survey,"model":"Pilot B1","revision":SOURCE,"projection_sha256":hash(EXPECTED.as_bytes()),
        "totals":totals,"cases":cases,"restart":boot,"timing":grid,"timing_sha256":hash(matrix.as_bytes())});
    let data = serde_json::to_string(&model)?;
    let mut files = Exports::new();
    files.insert("sessions.csv", summary);
    files.insert("measurements.csv", reading_study()?);
    println!("READINGS PASS. 88 deterministic variations, 7440 exchanges, 2366 changed voltages.");
    files.insert("timing.csv", matrix.to_string());
    files.insert("turns.csv", turns);
    files.insert("actions.csv", actions);
    files.insert("power-cuts.csv", resets);
    ensure!(VIEW.matches("__PAIR_DATA__").count() == 1);
    files.insert(
        "Pilot-Parity.html",
        VIEW.replace(
            "__PAIR_DATA__",
            &data.replace('<', "\\u003c").replace('&', "\\u0026"),
        ),
    );
    files.insert("parity.json", data);
    println!("SUMMARY {totals}");
    Ok(files)
}
fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    ensure!(
        fs::read(path)? == bytes,
        "readback mismatch: {}",
        path.display()
    );
    Ok(())
}
fn export(folder: &Path, files: &Exports) -> Result<String> {
    fs::create_dir(folder)
        .with_context(|| format!("Expected a new folder: {}", folder.display()))?;
    let mut hashes = String::new();
    for (name, text) in files {
        write_new(&folder.join(name), text.as_bytes())?;
        writeln!(hashes, "{}  {name}", hash(text.as_bytes()))?;
    }
    write_new(&folder.join("SHA256SUMS"), hashes.as_bytes())?;
    Ok(hash(hashes.as_bytes()))
}
fn main() -> Result<()> {
    let mut args = env::args_os().skip(1).peekable();
    let full = args.peek().is_some_and(|s| s == "--full");
    if full {
        args.next();
    }
    let folder = if let Some(path) = args.next() {
        ensure!(!path.to_string_lossy().starts_with("--"), "unknown option");
        PathBuf::from(path)
    } else {
        PathBuf::from(format!(
            "pilot-parity-{}",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis()
        ))
    };
    ensure!(
        args.next().is_none(),
        "usage: parity-check [--full] [NEW_FOLDER]"
    );
    ensure!(!folder.try_exists()?, "refusing to reuse an existing path");
    let files = generate(full)?;
    let checksum = export(&folder, &files)?;
    println!("LOCAL ONLY. No device or physical release verified.");
    println!("MANIFEST {checksum}");
    println!("Open {}", folder.join("Pilot-Parity.html").display());
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_and_no_overwrite() {
        let loc = env::temp_dir().join(format!(
            "b1-parity-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let files = generate(false).unwrap();
        let sum = export(&loc, &files).unwrap();
        assert!(export(&loc, &files).is_err());
        assert_eq!(sum, hash(&fs::read(loc.join("SHA256SUMS")).unwrap()));
        let value: Value =
            serde_json::from_slice(&fs::read(loc.join("parity.json")).unwrap()).unwrap();
        for (file, total) in [
            ("turns.csv", 1860),
            (
                "actions.csv",
                value["totals"]["actions"].as_u64().unwrap() as usize,
            ),
            ("sessions.csv", 22),
            ("power-cuts.csv", 16),
            ("timing.csv", 1584),
            ("measurements.csv", 88),
        ] {
            let s = fs::read_to_string(loc.join(file)).unwrap();
            let width = s.lines().next().unwrap().split(',').count();
            assert_eq!(s.lines().count(), 1 + total);
            assert!(s.lines().all(|row| row.split(',').count() == width));
        }
        for name in files.keys() {
            fs::remove_file(loc.join(name)).unwrap();
        }
        fs::remove_file(loc.join("SHA256SUMS")).unwrap();
        fs::remove_dir(loc).unwrap();
    }
    #[test]
    fn omit_no_decision_and_no_spurious_completions() {
        let src = serde_json::from_str::<Vec<Value>>(EXPECTED).unwrap();
        let mut rows = compatible_pairs().unwrap();
        let boot = boot_study().unwrap();
        assert!(validate(&rows, &boot, &src).is_ok());
        rows[2].run.session_stop_completed = true;
        assert!(validate(&rows, &boot, &src).is_err());
        rows[2].run.session_stop_completed = false;
        rows[0].run.turns.pop();
        assert!(validate(&rows, &boot, &src).is_err());
    }
}
