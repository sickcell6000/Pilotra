//! Fixed complementary host-latency sensitivity experiment.
//! All inputs are closed, simulated values. No attached device or host link.
use super::*;

fn domain() -> Vec<(&'static str, Readback)> {
    // Start at first callback, replace callback duration with the ideal
    // transmission time, then vary the host time independently for each edge.
    let mut samples: BTreeMap<_, BTreeSet<u64>> = BTreeMap::new();
    for (dataset, tag) in [
        (
            include_str!("../../../../tests/vectors/phase-delay.csv"),
            "C_fixed",
        ),
        (
            include_str!("../../../../tests/vectors/lock-delay.csv"),
            "C_new_lock",
        ),
    ] {
        for row in dataset.lines().skip(1) {
            let a: Vec<_> = row.split(',').collect();
            let kind = if a[3] == "C_to_B" { "B_return" } else { tag };
            let ns = a[7].parse::<u64>().unwrap() - 3944 + (300_000_000_000u64).div_ceil(115200);
            for ms in 0..=30 {
                let tick = (ns + ms * 1_000_000).div_ceil(TICK * 1_000_000);
                samples.entry((kind, a[1])).or_default().insert(tick);
            }
        }
    }
    let mut all = Vec::new();
    for kind in ["C_fixed", "C_new_lock"] {
        for &car_c in &samples[&(kind, "EVCC")] {
            for &station_c in &samples[&(kind, "SECC")] {
                for &car_b in &samples[&("B_return", "EVCC")] {
                    for &station_b in &samples[&("B_return", "SECC")] {
                        all.push((
                            kind,
                            Readback {
                                car_c,
                                station_c,
                                car_b,
                                station_b,
                                wait_for_b: true,
                                local_b: true,
                            },
                        ));
                    }
                }
            }
        }
    }
    assert_eq!(all.len(), 225);
    all
}

fn test_pair(
    standard: Standard,
    ex: Example,
    flight: (u64, u64),
    base: &MatchedRun,
    kind: &str,
    lag: Readback,
) -> String {
    let (go, back) = flight;
    let dc = (lag.car_c - 1) * TICK;
    let c_hold = lag.station_c.saturating_sub(lag.car_c + go) * TICK;
    let db = if base.ordinary_shutdown {
        lag.car_b * TICK
    } else {
        0
    };
    let b_hold = if base.ordinary_shutdown {
        lag.station_b.saturating_sub(lag.car_b + go) * TICK
    } else {
        0
    };
    let got = pair_with_clock(standard, ex, NORMAL_DELAY, flight, Wave::Zero, lag)
        .unwrap_or_else(|e| panic!("{standard:?} {ex:?} {flight:?} {lag:?}: {e:#}"));
    // Only compare A/B control when the car's own report cannot guarantee
    // that its peer has already received the local B indication.
    if b_hold > 0 {
        let control = Readback {
            local_b: false,
            ..lag
        };
        let rejected = pair_with_clock(standard, ex, NORMAL_DELAY, flight, Wave::Zero, control)
            .expect_err("control must expose the station observation lag");
        assert_eq!(rejected.to_string(), "Welding was not accepted (Failed)");
    }
    let mut expected = base.run.clone();
    let mut first = true;
    for v in &mut expected.turns {
        if v.stage < Stage::Cable {
            continue;
        }
        let shift = match v.stage {
            Stage::Welding => dc + db,
            Stage::End => dc + db + b_hold,
            _ => dc,
        };
        v.request_ms += shift;
        v.reply_ms += shift;
        v.processed_ms += shift;
        if first {
            assert_eq!(v.stage, Stage::Cable);
            first = false;
            // Cable processing is already delayed by 30 ticks.
            assert!(go + back + c_hold / TICK < 30);
            v.reply_ms += c_hold;
        }
        if v.stage == Stage::Welding {
            v.reply_ms += b_hold;
            v.processed_ms += b_hold;
        }
    }
    assert!(!first);
    let mut locked = false;
    for (ms, action) in &mut expected.actions {
        if locked {
            *ms += dc;
        }
        if *action == "Locked" {
            locked = true;
        }
        if matches!(*action, "SessionStopped" | "Released") {
            *ms += db + b_hold;
        }
    }
    let shift = dc + db + b_hold;
    expected.elapsed_ms += shift;
    assert!(locked);
    assert_eq!(got.run, expected, "{lag:?}");
    assert_eq!(got.finish_ms, base.finish_ms + shift);
    assert!(got.final_outputs_off && got.run.released);
    assert_eq!(base.last_welding_mv, got.last_welding_mv);
    assert_eq!(base.integrated_mwh, got.integrated_mwh);
    assert_eq!(base.documents, got.documents);
    assert_eq!(base.unsent_on_timeout, got.unsent_on_timeout);
    if got.ordinary_shutdown {
        let when = |k: &str| got.run.actions.iter().find(|x| x.1 == k).unwrap().0;
        let turn = |k: Stage| got.run.turns.iter().find(|t| t.stage == k).unwrap();
        let b = when("B");
        assert_eq!(b, turn(Stage::Stop).processed_ms);
        assert_eq!(when("Opened"), b);
        assert_eq!(turn(Stage::Welding).request_ms, b + db);
        assert!(turn(Stage::Welding).reply_ms >= b + lag.station_b * TICK);
        assert_eq!(got.last_welding_mv, Some(230000));
    }
    format!("HOST,{},{ex:?},{kind},{go},{back},{},{},{},{},{c_hold},{b_hold},{shift},{},{},{},{},{:?},{},NOT_VERIFIED",
        standard.slug(),lag.car_c,lag.station_c,lag.car_b,lag.station_b,got.run.elapsed_ms,got.run.turns.len(),got.documents,got.ordinary_shutdown,got.run.reason,usize::from(b_hold>0))
}
fn sweep_host(std: Standard, ex: Example, single: Option<(u64, u64)>) -> Vec<String> {
    let mut log = Vec::new();
    let combos = domain();
    for go in 1..=12 {
        for back in 1..=12 {
            if single.is_some_and(|v| v != (go, back)) {
                continue;
            }
            let envelope = (go, back) == (1, 1) || (go, back) == (12, 12);
            let mut base = None;
            for &(kind, lag) in &combos {
                let early = lag.station_c > lag.car_c + go || lag.station_b > lag.car_b + go;
                if single.is_none() && !envelope && !early {
                    continue;
                }
                let original =
                    base.get_or_insert_with(|| pair_at(std, ex, NORMAL_DELAY, (go, back)).unwrap());
                log.push(test_pair(std, ex, (go, back), original, kind, lag));
            }
        }
    }
    log
}
fn run(full: bool) {
    let jobs: Vec<_> = Standard::ALL
        .into_iter()
        .flat_map(|s| {
            Example::ALL
                .into_iter()
                .filter(|x| {
                    !matches!(
                        x,
                        Example::WaitForUserExpired
                            | Example::WaitForParamsExpired
                            | Example::WaitForLockExpired
                    )
                })
                .map(move |x| (s, x))
        })
        .collect();
    assert_eq!(jobs.len(), 16);
    if full {
        // Each worker owns whole, isolated sessions. Join in a stable order
        // so that comparisons are independent of host scheduling.
        let routes: Vec<_> = (1..=12)
            .flat_map(|a| (1..=12).map(move |b| (a, b)))
            .collect();
        for batch in routes.chunks(9) {
            let jobs = &jobs;
            std::thread::scope(|scope| {
                let tasks: Vec<_> = batch
                    .iter()
                    .map(|&route| {
                        scope.spawn(move || {
                            let mut rows = Vec::with_capacity(3600);
                            for &(s, x) in jobs {
                                rows.extend(sweep_host(s, x, Some(route)));
                            }
                            assert_eq!(rows.len(), 3600);
                            rows
                        })
                    })
                    .collect();
                for t in tasks {
                    for row in t.join().unwrap() {
                        println!("{row}");
                    }
                }
            });
        }
        return;
    }
    for batch in jobs.chunks(4) {
        std::thread::scope(|scope| {
            let tasks: Vec<_> = batch
                .iter()
                .map(|&(s, x)| scope.spawn(move || sweep_host(s, x, None)))
                .collect();
            for t in tasks {
                for row in t.join().unwrap() {
                    println!("{row}");
                }
            }
        });
    }
}

#[test]
#[ignore = "Additional synthetic timing limits, including slower host assumptions"]
fn delivery_edges() {
    run(false);
}

#[test]
#[ignore = "All 144 directional timings for every synthetic host combination"]
fn delivery_full() {
    run(true);
}
