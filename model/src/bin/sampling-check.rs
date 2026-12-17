//! Standalone benchmark. Both endpoints and all observations remain in memory.
//! The only argument is a new folder for the summary tables and viewer.
use anyhow::{ensure, Context, Result};
use pilot_b1_model::bench::paired_observations;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fmt::Write as _,
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const VIEW: &str = include_str!("../../view/sampling.html");
const FIXED: &str = include_str!("../../tests/vectors/phase-delay.csv");
const FRESH: &str = include_str!("../../tests/vectors/lock-delay.csv");
const HEADER:&str="profile,case,ev_c_ticks,se_c_ticks,ev_b_ticks,se_b_ticks,baseline_ms,waited_ms,added_ms,cable_reply_held,control_weld_rejected,turns,reason,virtual_mWh,normal_end,virtual_outputs_off,physical_release";
const MARK: &str = "@@OBSERVED@@";
type Exports = BTreeMap<&'static str, String>;

fn check_view() -> Result<Value> {
    ensure!(VIEW.matches(MARK).count() == 1);
    let model = VIEW
        .split_once("<script id=\"measurements\" type=\"application/json\">")
        .and_then(|(_, body)| body.split_once("</script>"))
        .context("viewer data")?
        .0;
    let graph: Value = serde_json::from_str(&model.replace(MARK, "{}"))?;
    for (key, data, cases) in [("points", FIXED, 400), ("fresh", FRESH, 200)] {
        let mut unique = BTreeSet::new();
        for record in data.lines().skip(1) {
            let row: Vec<_> = record.split(',').collect();
            ensure!(row.len() == 9);
            let id = match (row[1], row[3]) {
                ("EVCC", "B_to_C") => "ec",
                ("EVCC", "C_to_B") => "eb",
                ("SECC", "B_to_C") => "sc",
                ("SECC", "C_to_B") => "sb",
                _ => anyhow::bail!("unknown timing record"),
            };
            let k = row[2].parse::<usize>()?;
            let ns = row[7].parse::<u64>()?;
            let tick = row[8].parse::<u64>()?;
            ensure!(k < 50 && unique.insert((row[0], id, k)));
            ensure!(ns.div_ceil(30_000_000) == tick);
            ensure!(
                graph[key][row[0]][id][k] == json!([ns, tick]),
                "inconsistent viewer timing"
            );
        }
        ensure!(unique.len() == cases);
    }
    Ok(graph)
}
fn entry(row: &str, qualified: bool, graph: &Value) -> Result<(String, Value)> {
    let fields: Vec<_> = row.split(',').collect();
    ensure!(fields.len() == 17);
    let f = |n: usize| fields[n].parse::<u64>();
    ensure!(matches!(fields[0], "din" | "iso2"));
    ensure!(fields[1].bytes().all(|c| c.is_ascii_alphanumeric()));
    ensure!(fields[12].bytes().all(|c| c.is_ascii_alphabetic()));
    let locked = !matches!(
        fields[1],
        "WaitForUserExpired" | "WaitForParamsExpired" | "WaitForLockExpired"
    );
    ensure!(
        graph["lockCases"]
            .as_array()
            .context("lock data")?
            .iter()
            .any(|v| v == fields[1])
            == locked
    );
    ensure!(locked || !qualified);
    let ordinary = fields[14].parse::<bool>()?;
    ensure!(fields[15] == "true" && fields[16] == "NOT_VERIFIED");
    ensure!(f(6)?.checked_add(f(8)?) == Some(f(7)?));
    let delay = if qualified { 7..=8 } else { 2..=4 };
    ensure!(delay.contains(&f(2)?) && delay.contains(&f(3)?));
    ensure!((1..=2).contains(&f(4)?) && (1..=2).contains(&f(5)?));
    ensure!(f(9)? == u64::from(locked && f(3)? > f(2)? + 1));
    ensure!(f(10)? == u64::from(ordinary && f(5)? > 1));
    let values = json!([
        f(6)?,
        f(7)?,
        f(8)?,
        f(9)?,
        f(10)?,
        f(11)?,
        fields[12],
        f(13)?,
        u8::from(ordinary),
        u8::from(locked)
    ]);
    Ok((fields[..6].join("/"), values))
}
fn simulate() -> Result<Exports> {
    let graph = check_view()?;
    let mut keys = BTreeSet::new();
    let mut visible = Vec::new();
    let mut exports = Exports::new();
    for (mode, name, filename, n, expected) in [
        (false, "FIXED", "pairs-nominal.csv", 792, (288, 144)),
        (true, "NEW LOCK", "qualified-nominal.csv", 256, (128, 64)),
    ] {
        println!("Running {n} offline {name} cases ...");
        let mut csv = String::from(HEADER);
        csv.push('\n');
        let mut ok = 0;
        let mut failed_control = 0;
        let cases = paired_observations(mode);
        ensure!(cases.len() == n);
        for row in cases {
            let (key, line) = entry(&row, mode, &graph)?;
            ensure!(keys.insert(key.clone()));
            ok += usize::from(line[8] == 1);
            failed_control += usize::from(line[4] == 1);
            visible.push(format!("{}:{line}", serde_json::to_string(&key)?));
            writeln!(csv, "{row}")?;
        }
        ensure!((ok, failed_control) == expected, "changed outcome counts");
        println!("PASS {name}  {ok} ordinary / {} protective / {failed_control} premature diagnostic rejections in controls",n-ok);
        exports.insert(filename, csv);
    }
    let data = format!("{{{}}}", visible.join(","));
    ensure!(keys.len() == 1048 && !data.contains('<'));
    exports.insert("Pilot-Sampling.html", VIEW.replace(MARK, &data));
    Ok(exports)
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn new_file(path: &Path, content: &[u8]) -> Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(content)?;
    f.sync_all()?;
    drop(f);
    ensure!(fs::read(path)? == content, "file verification failed");
    Ok(())
}
fn export(folder: &Path, files: Exports) -> Result<String> {
    fs::create_dir(folder).with_context(|| format!("Need a new folder: {}", folder.display()))?;
    let mut hashes = String::new();
    for (name, content) in files {
        new_file(&folder.join(name), content.as_bytes())?;
        writeln!(hashes, "{}  {name}", hash(content.as_bytes()))?;
    }
    new_file(&folder.join("SHA256SUMS"), hashes.as_bytes())?;
    Ok(hash(hashes.as_bytes()))
}
fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let folder = if let Some(path) = args.next() {
        ensure!(
            !path.to_string_lossy().starts_with("--"),
            "usage: sampling-check [NEW_FOLDER]"
        );
        PathBuf::from(path)
    } else {
        PathBuf::from(format!(
            "pilot-sampling-{}",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis()
        ))
    };
    ensure!(args.next().is_none(), "usage: sampling-check [NEW_FOLDER]");
    ensure!(!folder.try_exists()?, "refusing to reuse a folder");
    let hash = export(&folder, simulate()?)?;
    println!("MANIFEST {hash}");
    println!("Local simulation only. No physical release verified.");
    println!("Open {}", folder.join("Pilot-Sampling.html").display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROW: &str = "din,Demo,2,2,1,2,14550,14610,60,0,1,93,AccuFull,2741,true,true,NOT_VERIFIED";
    #[test]
    fn fixture_and_viewer() {
        let graph = check_view().unwrap();
        let (key, values) = entry(ROW, false, &graph).unwrap();
        assert_eq!(key, "din/Demo/2/2/1/2");
        assert_eq!(
            values,
            json!([14550, 14610, 60, 0, 1, 93, "AccuFull", 2741, 1, 1])
        );
    }
    #[test]
    fn reject_mismatched_delay_and_physical_claim() {
        let graph = check_view().unwrap();
        assert!(entry(ROW, true, &graph).is_err());
        assert!(entry(&ROW.replace("14610", "14550"), false, &graph).is_err());
        assert!(entry(&ROW.replace("NOT_VERIFIED", "YES"), false, &graph).is_err());
    }
    #[test]
    fn refuse_existing_directory() {
        let folder = env::temp_dir();
        assert!(export(&folder, Exports::new()).is_err());
    }
}
