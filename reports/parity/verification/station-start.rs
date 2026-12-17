// Additional test body included only in a scratch copy of compat.rs.
// It records the four normal decisions and model timestamps, never frames.
#[test]
fn observe_station_opening_decisions() {
    for profile in Standard::ALL {
        for go in 1..=12u64 {
            for back in 1..=12u64 {
                for case in Example::ALL {
                    let pair = pair_at(profile, case, NORMAL_DELAY, (go, back)).unwrap();
                    let stages = [
                        Stage::Protocol,
                        Stage::Session,
                        Stage::Service,
                        Stage::Payment,
                    ];
                    let run = &pair.run;
                    assert!(run.turns.len() > stages.len());
                    assert_eq!(run.turns[4].stage, Stage::Authorize);
                    for (index, stage) in stages.into_iter().enumerate() {
                        let item = &run.turns[index];
                        assert_eq!(item.stage, stage);
                        assert_eq!(item.decision, Decision::Accepted);
                        println!(
                            "START,{profile:?},{go},{back},{case:?},{stage:?},{},{},{},{:?}",
                            item.request_ms, item.reply_ms, item.processed_ms, item.decision
                        );
                    }
                }
            }
        }
    }
}
