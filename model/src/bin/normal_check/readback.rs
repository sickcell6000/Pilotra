//! Read back this run's files before writing the completion marker.
//! There is no external report or packet input. Read-only paths below are
//! built from internal constants and the manifest produced by the exporter.
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

/// Split a single physical CSV record without treating a comma inside a
/// quoted terminal description as a separator. Keep the original spelling.
/// The fixed exports never put physical newlines inside a record.
fn columns(line: &str, width: usize) -> Result<Vec<&str>> {
    let mut rest = line;
    let mut fields = Vec::with_capacity(width);
    loop {
        let next = if rest.starts_with('"') {
            let mut i = 1;
            loop {
                let end = i + rest[i..].find('"').context("unfinished quoted column")?;
                if rest.as_bytes().get(end + 1) == Some(&b'"') {
                    i = end + 2;
                    continue;
                }
                break end + 1;
            }
        } else {
            let end = rest.find(',').unwrap_or(rest.len());
            ensure!(!rest[..end].contains('"'), "unexpected quote in CSV");
            end
        };
        fields.push(&rest[..next]);
        rest = &rest[next..];
        if rest.is_empty() {
            break;
        }
        rest = rest.strip_prefix(',').context("missing CSV separator")?;
    }
    ensure!(
        fields.len() == width,
        "expected {width} columns, found {}",
        fields.len()
    );
    Ok(fields)
}

fn check_terminal(text: &str, expected: &Value) -> Result<()> {
    let expected = expected.as_str().context("missing terminal description")?;
    if let Some(q) = text.strip_prefix('"') {
        ensure!(
            q.strip_suffix('"')
                .context("missing quote")?
                .replace("\"\"", "\"")
                == expected
        );
    } else {
        ensure!(text == expected);
    }
    Ok(())
}

// The regular (3 ms + 3 ms) export has its decision at the midpoint of
// the request and reply. Compute the first moment of each change in power.
// With P(0)=0, integral at t = t * P(t) - sum(change_time * delta_P).
// This avoids reusing the plant or summing the ledger's interval energies.
#[derive(Default)]
struct StepMeter {
    last_ms: i64,
    microwatts: i128,
    moment: i128,
}
impl StepMeter {
    fn measure(&mut self, sent: i64, received: i64, mv: i64, ma: i64) -> Result<i128> {
        ensure!(
            sent > self.last_ms && received - sent == 6 && mv > 0 && ma >= 0,
            "invalid regular sample timing or quantity"
        );
        let next = i128::from(mv) * i128::from(ma);
        self.moment += i128::from(sent + 3) * (next - self.microwatts);
        self.microwatts = next;
        self.last_ms = received;
        let nj = i128::from(received) * next - self.moment;
        ensure!(nj >= 0);
        Ok(nj)
    }
}

fn integer(value: &Value) -> Result<i64> {
    value.as_i64().context("expected integer in JSON report")
}
fn array(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .context("expected array in JSON report")
}
fn text(value: &Value) -> Result<&str> {
    value.as_str().context("expected text in JSON report")
}

fn compare_meter<'a>(session: &Value, rows: &mut impl Iterator<Item = &'a str>) -> Result<usize> {
    let readings = array(&session["samples"])?;
    ensure!(readings.len() as i64 == integer(&session["loops"])?);
    if readings.is_empty() {
        return Ok(0);
    }
    let plan = &session["plan"];
    let capacity = integer(&plan["capacity_wh"])?;
    ensure!(capacity > 0);
    let start = capacity * integer(&plan["target_soc"])? / 100 - integer(&plan["request_wh"])?;
    ensure!(start * 100 / capacity == integer(&plan["initial_soc"])?);
    let mut meter = StepMeter::default();
    let mut last = 0;
    for (i, sample) in readings.iter().enumerate() {
        let c = columns(rows.next().context("missing meter row")?, 11)?;
        ensure!(c[0] == text(&session["profile"])? && c[1] == text(&session["case"])?);
        let v = |i: usize| c[i].parse::<i64>();
        let (index, sent, received, requested, actual, limit, mv, soc, mwh) = (
            v(2)?,
            v(3)?,
            v(4)?,
            v(5)?,
            v(6)?,
            v(7)?,
            v(8)?,
            v(9)?,
            v(10)?,
        );
        ensure!(index == i as i64 + 1 && actual <= requested.min(limit));
        let expected = [index, received, requested, actual, limit, mwh, soc, mv];
        let point = array(sample)?;
        ensure!(point.len() == expected.len());
        for (field, val) in point.iter().zip(expected) {
            ensure!(integer(field)? == val, "chart differs at reading {index}")
        }
        let nj = meter.measure(sent, received, mv, actual)?;
        last = (nj + 1_800_000_000) / 3_600_000_000;
        ensure!(
            last == i128::from(mwh),
            "meter export differs at reading {index}"
        );
        if text(&session["case"])? != "pyplc-demo" {
            // SOC is quantized only after including the fractional starting
            // energy. A reported 79% can be 79.9% in the near-target case.
            const WH: i128 = 3_600_000_000_000;
            let calculated = (i128::from(start) * WH + nj) * 100 / (i128::from(capacity) * WH);
            ensure!(
                i128::from(soc) == calculated,
                "energy SOC differs at reading {index}"
            );
        }
    }
    ensure!(last == i128::from(integer(&session["total"])?));
    Ok(readings.len())
}

fn reconcile(dir: &Path, model: &Value) -> Result<usize> {
    let timings = fs::read_to_string(dir.join("schedules.csv"))?;
    let mut records = timings.lines();
    let mut keys = BTreeSet::new();
    let mut regular = BTreeMap::new();
    let mut delivered = 0;
    let mut responses = 0;
    columns(records.next().context("missing schedules header")?, 11)?;
    for row in array(&model["schedules"])? {
        let q = columns(records.next().context("missing schedule")?, 11)?;
        let values = array(row)?;
        ensure!(values.len() == 9);
        for (i, value) in values.iter().enumerate() {
            if let Some(s) = value.as_str() {
                ensure!(q[i] == s)
            } else {
                ensure!(q[i].parse::<i64>()? == integer(value)?)
            }
        }
        ensure!(q[9] == "true" && q[10].len() == 64 && keys.insert((q[0], q[1], q[2])));
        delivered += q[5].parse::<i64>()?;
        responses += q[6].parse::<i64>()?;
        if q[2] == "Regular" {
            regular.insert((q[0], q[1]), q);
        }
    }
    ensure!(records.next().is_none());
    ensure!(
        delivered == integer(&model["counts"]["all_exi"])?
            && responses == integer(&model["counts"]["all_readings"])?
    );

    let sessions = fs::read_to_string(dir.join("sessions.csv"))?;
    let mut summary = sessions.lines();
    columns(summary.next().context("missing sessions header")?, 14)?;
    let samples = fs::read_to_string(dir.join("meter.csv"))?;
    let mut rows = samples.lines();
    columns(rows.next().context("missing meter header")?, 11)?;
    let mut verified = 0;
    for session in array(&model["sessions"])? {
        let c = columns(summary.next().context("missing session")?, 14)?;
        let (profile, case) = (text(&session["profile"])?, text(&session["case"])?);
        ensure!(c[0] == profile && c[1] == case && c[2] == text(&session["outcome"])?);
        let base = regular
            .remove(&(profile, case))
            .context("missing regular schedule")?;
        ensure!(base[3..6] == c[2..5] && base[6..8] == c[7..9] && c[13] == base[10]);
        for (i, k) in [
            (3, "ms"),
            (4, "messages"),
            (5, "second"),
            (7, "loops"),
            (8, "total"),
        ] {
            ensure!(c[i].parse::<i64>()? == integer(&session[k])?);
        }
        check_terminal(c[9], &session["evcc"])?;
        check_terminal(c[10], &session["secc"])?;
        ensure!(
            c[11] == "true" && c[12] == "A" && session["off"] == true && session["pilot"] == "A"
        );
        ensure!(session["session_stop"] == (c[2] == "Completed"));
        verified += compare_meter(session, &mut rows)
            .with_context(|| format!("meter readback for {profile}/{case}"))?;
    }
    ensure!(
        regular.is_empty() && summary.next().is_none() && rows.next().is_none(),
        "extra report rows"
    );
    Ok(verified)
}

pub(super) fn verify(dir: &Path, manifest: &str) -> Result<usize> {
    let mut seen = BTreeSet::new();
    for row in manifest.lines() {
        let (digest, name) = row.split_once("  ").context("incomplete manifest line")?;
        ensure!(seen.insert(name));
        let bytes = fs::read(dir.join(name))?;
        ensure!(
            digest == format!("{:x}", Sha256::digest(&bytes)),
            "readback checksum mismatch: {name}"
        );
        // The other seven tables have a fixed schema with one record per line.
        if name.ends_with(".csv") && !matches!(name, "meter.csv" | "sessions.csv" | "schedules.csv")
        {
            let mut lines = std::str::from_utf8(&bytes)?.lines();
            let count = lines
                .next()
                .context("empty report table")?
                .split(',')
                .count();
            for line in lines {
                columns(line, count).with_context(|| format!("invalid row in {name}"))?;
            }
        }
    }
    ensure!(
        seen.len() == 12 && seen.contains("Pilot-Normal.html") && seen.contains("results.json")
    );
    let payload = fs::read_to_string(dir.join("results.json"))?;
    let html = fs::read_to_string(dir.join("Pilot-Normal.html"))?;
    ensure!(
        html.contains(&payload.replace('<', "\\u003c").replace('&', "\\u0026")),
        "HTML and JSON differ"
    );
    reconcile(dir, &serde_json::from_str(&payload)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoted_terminal_text_does_not_shift_the_trailing_fields() {
        assert_eq!(columns("a,\"b, c\",d,", 4).unwrap()[2], "d");
        let q = columns("x,\"a\"\"b\",y", 3).unwrap();
        check_terminal(q[1], &Value::from("a\"b")).unwrap();
        for bad in [
            "a,b, c,d,",
            "a,\"unterminated,d,e",
            "a,\"b\"c,d,e",
            "a,b,\"c",
        ] {
            assert!(columns(bad, 4).is_err());
        }
    }
    #[test]
    fn power_step_moment_handles_rise_derating_and_cutoff() {
        let mut steps = StepMeter::default();
        assert_eq!(
            steps.measure(300, 306, 360_000, 20_000).unwrap(),
            21_600_000_000
        );
        // 106 ms at 7,200 W followed by 3 ms at 3,600 W.
        assert_eq!(
            steps.measure(406, 412, 360_000, 10_000).unwrap(),
            774_000_000_000
        );
        assert_eq!(
            steps.measure(512, 518, 360_000, 0).unwrap(),
            1_144_800_000_000
        );
        assert!(steps.measure(500, 506, 360_000, 0).is_err());
    }
}
