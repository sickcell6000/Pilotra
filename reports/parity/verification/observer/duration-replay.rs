// Attach only to a disposable copy of sampled.rs. Synthetic records are
// restricted to two normal examples in the current case table.
#[cfg(test)]
mod duration_replay {
    use super::*;
    type Views<'a> = Vec<Vec<&'a str>>;
    fn number(v: &str) -> u64 {
        v.parse().unwrap()
    }
    fn arrival(v: &[&str], budget: Option<u64>) -> u64 {
        if let Some(ms) = budget {
            number(v[6]) + 300_000_000_000_u64.div_ceil(115_200) + ms * 1_000_000
        } else {
            number(v[7])
        }
    }
    fn start_of(v: &[&str], state: &str) -> u64 {
        assert_eq!(v[15], state);
        // First complete, accepted observation, corrected to application origin.
        let abs = number(v[7]) - number(v[16]);
        assert!(abs.is_multiple_of(1_000_000));
        abs / 1_000_000 - number(v[3])
    }
    fn latest(window: &Views<'_>, role: &str, at: u64, budget: Option<u64>, desired: &str) {
        let row = window
            .iter()
            .rev()
            .find(|v| v[2] == role && arrival(v, budget) <= (at + number(v[3])) * 1_000_000)
            .unwrap();
        assert_eq!(
            (row[9], row[10], row[11], row[12]),
            ("true", "false", "Observed", desired),
            "{role} at {at}"
        );
    }
    #[test]
    fn continuous_demo_feedback() {
        let frames: Views<'_> = include_str!("duration-window.csv")
            .lines()
            .skip(1)
            .map(|r| r.split(',').collect())
            .collect();
        assert_eq!(frames.len(), 2152);
        assert!(frames.iter().all(|r| r.len() == 18));
        let mut tried = 0;
        let mut skipped = 0;
        for case in [Example::Demo, Example::DriverStop] {
            for harness in ["Ccs1", "Ccs2"] {
                let data: Views<'_> = frames
                    .iter()
                    .filter(|v| v[0] == format!("{case:?}") && v[1] == harness)
                    .cloned()
                    .collect();
                let edge = |role: &str, state: &str| {
                    let rows: Vec<_> = data
                        .iter()
                        .filter(|r| r[2] == role && r[15] == state)
                        .collect();
                    assert_eq!(rows.len(), 1);
                    let v = rows[0];
                    assert_eq!(
                        (v[9], v[10], v[11], v[12]),
                        ("true", "false", "Observed", state)
                    );
                    let start = start_of(v, state);
                    for prev in data
                        .iter()
                        .filter(|r| r[2] == role && number(r[4]) < number(v[4]))
                    {
                        if number(prev[7]) >= (start + number(prev[3])) * 1_000_000 {
                            assert!(prev[11] != "Observed" || prev[12] != state);
                        }
                    }
                    v
                };
                let [ec, sc, eb, sb] = [
                    edge("EVCC", "C"),
                    edge("SECC", "C"),
                    edge("EVCC", "B"),
                    edge("SECC", "B"),
                ];
                let c = start_of(ec, "C");
                let b = start_of(eb, "B");
                assert_eq!(c, start_of(sc, "C"));
                assert_eq!(b, start_of(sb, "B"));
                for (group, budget) in [
                    ("callback", None),
                    ("serial", Some(0)),
                    ("serial_plus_8", Some(8)),
                ] {
                    let due = |v: &[&str]| {
                        let shift = arrival(v, budget) - number(v[7]);
                        let target = (number(v[16]) + shift).div_ceil(TICK * 1_000_000);
                        if budget.is_none() {
                            assert_eq!(target, number(v[17]));
                        }
                        target
                    };
                    let lag = Readback {
                        car_c: due(ec),
                        station_c: due(sc),
                        car_b: due(eb),
                        station_b: due(sb),
                        wait_for_b: true,
                        local_b: true,
                    };
                    if lag.car_c != number(ec[17]) {
                        // A different C delay would move the B stimulus. Do not combine
                        // the old B series with that counterfactual session.
                        println!("DEFER,{case:?},{harness},{group},C timing moved");
                        skipped += 2;
                        continue;
                    }
                    assert!(lag.car_c + 1 >= lag.station_c && lag.car_b + 1 >= lag.station_b);
                    for standard in Standard::ALL {
                        let reference = pair_at(standard, case, NORMAL_DELAY, (1, 1)).unwrap();
                        let run =
                            pair_with_clock(standard, case, NORMAL_DELAY, (1, 1), Wave::Zero, lag)
                                .unwrap();
                        check(&reference, lag, 1, &run, &mut Totals::default());
                        let action =
                            |name: &str| run.run.actions.iter().find(|a| a.1 == name).unwrap().0;
                        let step =
                            |stage: Stage| run.run.turns.iter().find(|v| v.stage == stage).unwrap();
                        assert!(run.ordinary_shutdown && run.final_outputs_off);
                        assert_eq!((action("C"), action("B"), action("Opened")), (c, b, b));
                        assert_eq!(action("Locked"), c + 30);
                        let cab = step(Stage::Cable);
                        let weld = step(Stage::Welding);
                        assert_eq!(cab.request_ms, c + lag.car_c * TICK);
                        assert_eq!(weld.request_ms, b + lag.car_b * TICK);
                        for (role, phase, t) in [
                            ("EVCC", "C", cab.request_ms),
                            ("SECC", "C", cab.reply_ms),
                            ("EVCC", "B", weld.request_ms),
                            ("SECC", "B", weld.reply_ms),
                            ("EVCC", "B", action("SessionStopped")),
                            ("EVCC", "B", action("Released")),
                        ] {
                            latest(&data, role, t, budget, phase);
                        }
                        println!("DIRECT,{},{case:?},{harness},{group},{},{},{},{},{c},{},{},{b},{},{},{},{},{},{},{},true,NOT_VERIFIED",
                standard.slug(),lag.car_c,lag.station_c,lag.car_b,lag.station_b,cab.request_ms,cab.reply_ms,weld.request_ms,weld.reply_ms,action("SessionStopped"),action("Released"),run.run.turns.len(),run.documents,run.integrated_mwh);
                        tried += 1;
                    }
                }
            }
        }
        assert_eq!(tried + skipped, 24);
        assert!(tried >= 8);
    }
}
