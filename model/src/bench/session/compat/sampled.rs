//! Offline differential runs with independent simulated indication times.
//! No hardware, sockets, files from a device or control interfaces.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(Default, Clone, Copy, Debug)]
pub(super) struct Readback {
    pub(super) car_c: u64,
    station_c: u64,
    pub(super) car_b: u64,
    station_b: u64,
    pub(super) wait_for_b: bool,
    pub(super) local_b: bool,
}
impl Readback {
    pub(super) fn station(self, c: bool) -> u64 {
        if c {
            self.station_c
        } else {
            self.station_b
        }
    }
}

// Each edge is varied independently. This is a Cartesian envelope of the
// observed tick counts, not a claim about simultaneous hardware traces.
fn clocks(qualified: bool) -> Vec<Readback> {
    let samples = include_str!("../../../../tests/vectors/phase-delay.csv");
    assert_eq!(
        format!("{:x}", Sha256::digest(samples.as_bytes())),
        "ca23b8d28dcd407ebfaa797590531e3858130b962f06dc2d1bb3e75e6dcc9e1c"
    );
    let mut spans = BTreeMap::<_, BTreeSet<u64>>::new();
    for line in samples.lines().skip(1) {
        let row: Vec<_> = line.split(',').collect();
        let ticks = row[7].parse::<u64>().unwrap().div_ceil(TICK * 1_000_000);
        assert_eq!(ticks.to_string(), row[8]);
        spans
            .entry((row[0], row[1], row[3]))
            .or_default()
            .insert(ticks);
    }
    assert_eq!(spans.len(), 8);
    if qualified {
        let locks = include_str!("../../../../tests/vectors/lock-delay.csv");
        assert_eq!(
            format!("{:x}", Sha256::digest(locks.as_bytes())),
            "1f8cb4aaea6c234b31a9478936bea517a433ec88b2be11c4c124fe5381d40022"
        );
        spans.retain(|key, _| key.2 == "C_to_B");
        for line in locks.lines().skip(1) {
            let row: Vec<_> = line.split(',').collect();
            let ticks = row[7].parse::<u64>().unwrap().div_ceil(TICK * 1_000_000);
            assert_eq!(ticks.to_string(), row[8]);
            assert_eq!(row[3], "B_to_C");
            spans
                .entry((row[0], row[1], row[3]))
                .or_default()
                .insert(ticks);
        }
        assert_eq!(spans.len(), 8);
    }
    for role in ["EVCC", "SECC"] {
        for edge in ["B_to_C", "C_to_B"] {
            assert_eq!(spans[&("Ccs1", role, edge)], spans[&("Ccs2", role, edge)]);
        }
    }
    let mut v = Vec::new();
    for &car_c in &spans[&("Ccs1", "EVCC", "B_to_C")] {
        for &station_c in &spans[&("Ccs1", "SECC", "B_to_C")] {
            for &car_b in &spans[&("Ccs1", "EVCC", "C_to_B")] {
                for &station_b in &spans[&("Ccs1", "SECC", "C_to_B")] {
                    v.push(Readback {
                        car_c,
                        station_c,
                        car_b,
                        station_b,
                        wait_for_b: true,
                        local_b: false,
                    });
                }
            }
        }
    }
    assert_eq!(v.len(), if qualified { 16 } else { 36 });
    v
}

#[derive(Clone, Default)]
struct Totals {
    sessions: usize,
    completed: usize,
    acted: usize,
    late_c: usize,
    early_weld: usize,
    turns: usize,
    documents: usize,
    shift: u64,
}

fn check(base: &MatchedRun, lag: Readback, go: u64, got: &MatchedRun, t: &mut Totals) {
    let mut expected = base.run.clone();
    let locked = expected.actions.iter().any(|(_, label)| *label == "Locked");
    let offset = if locked { (lag.car_c - 1) * TICK } else { 0 };
    let wait = if locked {
        lag.station_c.saturating_sub(lag.car_c + go)
    } else {
        0
    };
    let b_delay = if base.ordinary_shutdown && lag.wait_for_b {
        lag.car_b * TICK
    } else {
        0
    };
    let mut first = true;
    for v in &mut expected.turns {
        if v.stage >= Stage::Cable {
            assert!(locked);
            v.request_ms += offset;
            v.processed_ms += offset;
            v.reply_ms += offset;
            if v.stage >= Stage::Welding {
                v.request_ms += b_delay;
                v.processed_ms += b_delay;
                v.reply_ms += b_delay;
            }
            if first {
                assert_eq!(v.stage, Stage::Cable);
                v.reply_ms += wait * TICK;
                first = false;
            }
        }
    }
    assert_eq!(!first, locked);
    let mut after_lock = false;
    for (ms, label) in &mut expected.actions {
        if after_lock {
            *ms += offset;
            if matches!(*label, "SessionStopped" | "Released") {
                *ms += b_delay;
            }
        }
        if *label == "Locked" {
            after_lock = true;
        }
    }
    expected.elapsed_ms += offset + b_delay;
    assert_eq!(expected, got.run, "{lag:?}");
    assert_eq!(base.ordinary_shutdown, got.ordinary_shutdown);
    assert!(got.final_outputs_off && got.run.released);
    assert_eq!(base.integrated_mwh, got.integrated_mwh);
    assert_eq!(base.last_welding_mv, got.last_welding_mv);
    assert_eq!(base.unsent_on_timeout, got.unsent_on_timeout);
    assert_eq!(base.finish_ms + offset + b_delay, got.finish_ms);
    assert_eq!(base.documents, got.documents);
    assert_eq!(base.stream_reads, got.stream_reads);
    let action = |label: &str| got.run.actions.iter().find(|v| v.1 == label).unwrap().0;
    if locked {
        let cable = got
            .run
            .turns
            .iter()
            .find(|v| v.stage == Stage::Cable)
            .unwrap();
        assert_eq!(cable.request_ms, action("C") + lag.car_c * TICK);
        assert!(cable.reply_ms >= action("C") + lag.station_c * TICK);
        assert_eq!(action("Locked"), action("C") + TICK);
    }
    if got.ordinary_shutdown {
        let b = action("B");
        let weld = got
            .run
            .turns
            .iter()
            .find(|v| v.stage == Stage::Welding)
            .unwrap();
        let stop = got
            .run
            .turns
            .iter()
            .find(|v| v.stage == Stage::Stop)
            .unwrap();
        assert_eq!(stop.processed_ms, b);
        assert_eq!(action("Opened"), b);
        assert_eq!(weld.request_ms, b + b_delay);
        assert!(weld.reply_ms >= b + lag.station_b * TICK);
        assert!(action("Released") >= b + lag.car_b.max(lag.station_b) * TICK);
        assert_eq!(got.last_welding_mv, Some(230000));
    }
    t.completed += usize::from(got.ordinary_shutdown);
    t.acted += usize::from(locked);
    t.late_c += usize::from(wait > 0);
    t.sessions += 1;
    t.turns += got.run.turns.len();
    t.documents += got.documents;
    t.shift += offset + b_delay;
}

fn sweep(
    standard: Standard,
    go: u64,
    returns: u64,
    detailed: bool,
    qualified: bool,
) -> Vec<String> {
    let clocks = clocks(qualified);
    let mut lines = Vec::new();
    for example in Example::ALL {
        // Only cases actually reaching the synthetic lock indication can
        // use the separate new-lock measurement.
        if qualified
            && matches!(
                example,
                Example::WaitForLockExpired
                    | Example::WaitForUserExpired
                    | Example::WaitForParamsExpired
            )
        {
            continue;
        }
        let mut totals = vec![Totals::default(); clocks.len()];
        for back in 1..=returns {
            let base = pair_at(standard, example, NORMAL_DELAY, (go, back)).unwrap();
            if qualified {
                assert!(base.run.actions.iter().any(|v| v.1 == "Locked"));
            }
            for (j, &lag) in clocks.iter().enumerate() {
                let got =
                    pair_with_clock(standard, example, NORMAL_DELAY, (go, back), Wave::Zero, lag)
                        .unwrap_or_else(|e| {
                            panic!("{standard:?} {example:?} {go}/{back} {lag:?}: {e:#}")
                        });
                let t = &mut totals[j];
                check(&base, lag, go, &got, t);
                // Differential control: same samples, but send the diagnostic
                // immediately on opening, without waiting for the car's B.
                if base.ordinary_shutdown {
                    let old = Readback {
                        wait_for_b: false,
                        ..lag
                    };
                    let control = pair_with_clock(
                        standard,
                        example,
                        NORMAL_DELAY,
                        (go, back),
                        Wave::Zero,
                        old,
                    );
                    if go < lag.station_b {
                        let err = control.expect_err("early Welding must not be accepted");
                        assert_eq!(err.to_string(), "Welding was not accepted (Failed)");
                        t.early_weld += 1;
                    } else {
                        check(&base, old, go, &control.unwrap(), &mut Totals::default());
                    }
                }
                if detailed {
                    lines.push(format!("DETAIL,{},{example:?},{},{},{},{},{},{},{},{},{},{},{:?},{},{},{},NOT_VERIFIED",
                        standard.slug(),lag.car_c,lag.station_c,lag.car_b,lag.station_b,
                        base.run.elapsed_ms,got.run.elapsed_ms,t.shift,t.late_c,t.early_weld,
                        got.run.turns.len(),got.run.reason,got.integrated_mwh,got.ordinary_shutdown,
                        got.final_outputs_off));
                }
            }
        }
        for (lag, t) in clocks.iter().zip(totals) {
            assert_eq!(t.sessions as u64, returns);
            lines.push(format!(
                "SUMMARY,{},{example:?},{go},{},{},{},{},{},{},{},{},{},{},{},{}",
                standard.slug(),
                lag.car_c,
                lag.station_c,
                lag.car_b,
                lag.station_b,
                t.sessions,
                t.completed,
                t.acted,
                t.late_c,
                t.early_weld,
                t.turns,
                t.documents,
                t.shift
            ));
        }
    }
    lines
}

#[test]
fn sampled_nominal() {
    for standard in Standard::ALL {
        for row in sweep(standard, 1, 1, true, false) {
            println!("{row}");
        }
    }
}

#[test]
#[ignore = "Full offline differential matrix; run separately"]
fn sampled_grid() {
    run_grid(false);
}

#[test]
fn qualified_nominal() {
    for standard in Standard::ALL {
        for row in sweep(standard, 1, 1, true, true) {
            println!("{row}");
        }
    }
}

#[test]
#[ignore = "Full offline differential matrix with changing lock input"]
fn qualified_grid() {
    run_grid(true);
}

#[cfg(test)]
fn run_grid(qualified: bool) {
    let tasks: Vec<_> = Standard::ALL
        .into_iter()
        .flat_map(|s| (1..=12).map(move |n| (s, n)))
        .collect();
    for batch in tasks.chunks(4) {
        std::thread::scope(|scope| {
            let handles: Vec<_> = batch
                .iter()
                .map(|&(s, n)| scope.spawn(move || sweep(s, n, 12, false, qualified)))
                .collect();
            for h in handles {
                for row in h.join().unwrap() {
                    println!("{row}");
                }
            }
        });
    }
}

#[cfg(test)]
#[path = "delivery.rs"]
mod delivery;

/// Re-run the two sealed, short observation studies. Inputs are fixed. Only the
/// summarized numeric results are returned. No raw traffic is exposed.
pub fn paired_observations(qualified: bool) -> Vec<String> {
    let mut rows = Vec::new();
    for standard in Standard::ALL {
        for row in sweep(standard, 1, 1, true, qualified) {
            if let Some(detail) = row.strip_prefix("DETAIL,") {
                rows.push(detail.to_owned());
            }
        }
    }
    assert_eq!(rows.len(), if qualified { 256 } else { 792 });
    rows
}
