//! Additional, independent assertions about the normal DC transaction.
use super::fixtures::{fixture_crosscheck, power_crosscheck, FixtureEnd};
use super::*;

fn exercise(p: Standard, s: Scenario) -> Run {
    simulate(Config::for_case(p, s)).unwrap()
}
fn at(r: &Run, name: &str) -> Vec<u64> {
    r.rows
        .iter()
        .filter(|x| x.name == name)
        .map(|x| x.ms)
        .collect()
}

#[test]
fn verify_every_paired_spice_checkpoint() {
    for p in Standard::ALL {
        let mut completed = 0;
        for (i, code) in pilot_profiles().enumerate() {
            let run = fixture_pair(p, i).unwrap_or_else(|e| panic!("{p:?}/{code}: {e:#}"));
            assert_eq!(run.circuit, code);
            if run.outcome == Outcome::Completed {
                assert_eq!((run.total_mwh, run.v2g_frames), (3089, 48));
                completed += 1;
            } else {
                assert_eq!(run.outcome, Outcome::PilotOutOfRange);
                assert!(run.ledger.plan.is_none() && run.samples.is_empty());
                assert_eq!((run.total_mwh, run.v2g_frames), (0, 0));
            }
        }
        assert_eq!(completed, 12);
        assert!(fixture_pair(p, 24).is_err());
    }
}
#[test]
fn presence_and_pilot_cross_product() {
    let rows = fixture_crosscheck().unwrap();
    let count = |end| rows.iter().filter(|x| x.end == end).count();
    assert_eq!(count(FixtureEnd::NoPresence), 720);
    assert_eq!(count(FixtureEnd::PilotBlocked), 360);
    assert_eq!(count(FixtureEnd::StoppedNormally), 360);
    for r in rows {
        assert_eq!(
            (r.delivered_frames, r.total_mwh),
            if r.end == FixtureEnd::StoppedNormally {
                (48, 3089)
            } else {
                (0, 0)
            }
        );
    }
}
#[test]
fn separate_project_power_budgets_for_both_sides() {
    let rows = power_crosscheck().unwrap();
    assert_eq!(rows.len(), 625);
    assert_eq!(rows.iter().filter(|r| !r.two_matches).count(), 525);
    assert_eq!(
        rows.iter()
            .filter(|r| r.two_matches && !r.two_rails_within)
            .count(),
        64
    );
    assert_eq!(
        rows.iter()
            .filter(|r| r.two_matches && r.two_rails_within)
            .count(),
        36
    );
}
#[test]
fn demo_has_a_separate_clock_and_ledger() {
    for p in Standard::ALL {
        let r = exercise(p, Scenario::Demo);
        let plan = r.ledger.plan.unwrap();
        assert_eq!(
            (plan.initial_soc, plan.target_soc, plan.request_wh),
            (20, 98, 31_200)
        );
        assert_eq!(r.ledger.requests.first().unwrap().soc, 20);
        assert!(r
            .ledger
            .requests
            .iter()
            .all(|q| q.target_ma == 10_000 && q.target_mv == 230_000));
        let start = at(&r, "ContactorsClosed")[0];
        let end = at(&r, "TargetReached")[0];
        assert!((4680..4786).contains(&(end - start)));
        assert!(r.total_mwh < 4000 && r.total_mwh > 2000);
        assert_eq!(at(&r, "CableCheckReq").len(), 9);
        assert!(r.samples.iter().any(|s| s.soc_percent >= 98));
        assert_eq!(at(&r, "TargetReached").len(), 1);
    }
}
#[test]
fn actual_limits_are_sent_received_and_followed() {
    for p in Standard::ALL {
        let r = exercise(p, Scenario::Derating);
        let req = r
            .ledger
            .requests
            .iter()
            .map(|q| q.target_ma / 1000)
            .collect::<Vec<_>>();
        let res = r
            .ledger
            .replies
            .iter()
            .map(|q| q.present_ma / 1000)
            .collect::<Vec<_>>();
        assert_eq!(req, [50, 50, 50, 12, 12, 12, 50, 50]);
        assert_eq!(res, [15, 30, 12, 12, 12, 12, 27, 42]);
        assert_eq!(r.ledger.replies.iter().filter(|q| q.limiting).count(), 3);
        let r = exercise(p, Scenario::Taper);
        let mut steps = r
            .ledger
            .requests
            .iter()
            .map(|q| q.target_ma / 1000)
            .collect::<Vec<_>>();
        steps.dedup();
        assert_eq!(steps, [50, 25, 10, 5]);
        assert!((40_000..40_060).contains(&r.total_mwh));
    }
}
#[test]
fn waits_are_distinct_and_end_at_the_first_ready_poll() {
    for p in Standard::ALL {
        let auth = if p == Standard::Din {
            "ContractAuthenticationRes"
        } else {
            "AuthorizationRes"
        };
        for (s, expected) in [
            (Scenario::Immediate, [1, 1, 1]),
            (Scenario::Patient, [6, 4, 11]),
            (Scenario::Normal, [2, 1, 2]),
        ] {
            let r = exercise(p, s);
            for (name, rounds) in [auth, "ChargeParameterDiscoveryRes", "CableCheckRes"]
                .into_iter()
                .zip(expected)
            {
                let events = at(&r, name);
                assert_eq!(events.len(), rounds);
                assert!(events.windows(2).all(|w| w[1] - w[0] == 206));
            }
        }
    }
}
#[test]
fn waiting_for_external_feedback_and_discharge() {
    for p in Standard::ALL {
        let r = exercise(p, Scenario::Feedback);
        assert_eq!(at(&r, "Locked")[0] - at(&r, "LockRequested")[0], 450);
        assert_eq!(
            at(&r, "ContactorsClosed")[0] - at(&r, "ClosureRequested")[0],
            330
        );
        assert_eq!(r.ledger.residual_mv, [100_000, 70_000, 0]);
        assert!(at(&r, "SessionStopReq")[0] >= *at(&r, "WeldingDetectionRes").last().unwrap());
        assert_eq!(r.total_mwh, 3089);
        let r = exercise(p, Scenario::Ramp);
        let steps = at(&r, "PreChargeRes");
        assert_eq!(steps.len(), 7);
        assert_eq!(steps[6] - steps[0], 1236);
    }
}
#[test]
fn integral_does_not_borrow_the_final_total_or_formatted_status() {
    for p in Standard::ALL {
        let mut r = exercise(p, Scenario::Normal);
        r.samples[2].energy_mwh += 1;
        assert!(audit::verify(&r).is_err());
        r.samples[2].energy_mwh -= 1;
        r.ledger.replies[2].limit_ma -= 1;
        assert!(audit::verify(&r).is_err());
        r.ledger.replies[2].limit_ma += 1;
        r.ledger.plan.as_mut().unwrap().request_wh += 1;
        assert!(audit::verify(&r).is_err());
        r.ledger.plan.as_mut().unwrap().request_wh -= 1;
        audit::verify(&r).unwrap();
    }
}

#[test]
fn terminal_descriptions_remain_one_csv_column() {
    use super::report::csv_text;
    assert_eq!(csv_text("Completed"), "Completed");
    assert_eq!(csv_text("a,b"), "\"a,b\"");
    assert_eq!(csv_text("a\"b"), "\"a\"\"b\"");
    assert_eq!(csv_text("a\nb"), "\"a\nb\"");
    for p in Standard::ALL {
        let r = exercise(p, Scenario::Unplug);
        for terminal in [&r.evcc_end, &r.secc_end] {
            let field = csv_text(terminal);
            assert!(field.starts_with('"') && field.ends_with('"'));
            assert_eq!(&field[1..field.len() - 1], terminal);
        }
    }
}
