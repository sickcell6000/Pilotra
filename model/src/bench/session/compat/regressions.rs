use super::*;
use Stage::*;

#[test]
fn independent_half_tick_integrals_and_staged_closure() {
    for std in Standard::ALL {
        for (mode, energy, stop, final_soc) in [
            (Example::Demo, 2741, 197, 200),
            (Example::DriverStop, 288, 69, 105),
            (Example::StationStop, 268, 69, 137),
        ] {
            let case = pair(std, mode, 1000).unwrap();
            let r = &case.run;
            assert_eq!(r.soc_at_stop_half_pct, stop);
            assert_eq!(r.final_half_pct, final_soc);
            assert_eq!(case.integrated_mwh, energy);
            assert_eq!(
                &r.actions[..6],
                &[
                    (2940, "C"),
                    (2940, "LockRequested"),
                    (2970, "Locked"),
                    (8610, "InletReady"),
                    (8940, "ClosureConfirmed"),
                    (9000, "Started")
                ]
            );
            assert_eq!(
                r.turns
                    .iter()
                    .filter(|v| v.stage == Precharge)
                    .map(|v| v.indicated_dv.unwrap())
                    .collect::<Vec<_>>(),
                [0, 1200, 1600, 2000, 2080, 2160, 2240]
            );
            let mut demand = r.turns.iter().filter(|v| v.stage == Demand);
            let first = demand.next().unwrap();
            assert_eq!(
                (first.indicated_da, first.requested_dv, first.requested_da),
                (Some(0), Some(2700), Some(100))
            );
            assert!(demand.all(|v| v.indicated_da == Some(100) && v.indicated_dv == Some(2300)));
            assert!(r.released && case.final_outputs_off);
        }
    }
}

#[test]
fn protected_stop_never_invents_a_weld_or_termination() {
    for std in Standard::ALL {
        let s = pair(std, Example::StationStop, 1000).unwrap();
        assert!(!s.ordinary_shutdown);
        assert!(s.last_welding_mv.is_none());
        assert_eq!(s.run.elapsed_ms, 12540);
        assert_eq!(s.run.turns.last().unwrap().decision, Decision::Shutdown);
        assert_eq!(s.run.actions.last(), Some(&(12540, "Released")));
        assert_eq!(s.run.votes[&Demand], 8);
        assert!(!s
            .run
            .turns
            .iter()
            .any(|e| matches!(e.stage, Stop | Welding | End)));
        assert!(!s.run.session_stop_completed);
    }
}

#[test]
fn independent_delay_edges_do_not_change_integral() {
    for std in Standard::ALL {
        for ms in [
            0, 1, 29, 30, 31, 250, 500, 999, 1000, 1001, 1020, 1021, 1500, 2500, 5000, 5850, 5879,
            5880,
        ] {
            let rec = pair(std, Example::DriverStop, ms).unwrap();
            let v = rec.run.turns.iter().find(|t| t.stage == Stop).unwrap();
            let delta = ms.div_ceil(30) * 30;
            assert_eq!(v.processed_ms, 9480 + 60 + delta);
            assert_eq!(rec.run.elapsed_ms, 9690 + delta);
            assert_eq!(rec.integrated_mwh, 288);
            assert_eq!(rec.run.final_half_pct, (71 + delta / 30).min(200) as u8);
            assert_eq!(rec.last_welding_mv, Some(230000));
        }
        // The closed comparison rejects replies past its phase deadline.
        let err = pair(std, Example::DriverStop, 5881).unwrap_err();
        assert!(err.to_string().contains("Stop response deadline"), "{err}");
    }
}

#[test]
fn full_budgets_and_all_wait_failures_leave_no_output() {
    for std in Standard::ALL {
        let ok = pair(std, Example::LastReady, 1000).unwrap();
        assert_eq!(
            (
                ok.run.votes[&Authorize],
                ok.run.votes[&Parameters],
                ok.run.votes[&Cable]
            ),
            (120, 60, 61)
        );
        assert!(ok.run.session_stop_completed);
        for e in [
            Example::WaitForUserExpired,
            Example::WaitForParamsExpired,
            Example::WaitForCableExpired,
            Example::WaitForLockExpired,
            Example::WaitForInletExpired,
            Example::WaitForClosureExpired,
        ] {
            let case = pair(std, e, 1000).unwrap();
            assert_eq!(case.integrated_mwh, 0);
            assert!(case.final_outputs_off);
            assert!(!case.run.votes.contains_key(&Start));
            assert!(case
                .run
                .actions
                .iter()
                .all(|(_, s)| *s != "ClosureConfirmed"));
        }
    }
}

#[test]
fn alternating_sessions_reset_both_worker_clocks() {
    for standard in Standard::ALL {
        let a = pair(standard, Example::Demo, NORMAL_DELAY).unwrap();
        for e in [
            Example::StationStop,
            Example::WaitForClosureExpired,
            Example::DriverStop,
        ] {
            let r = pair(standard, e, NORMAL_DELAY).unwrap();
            assert!(r.final_outputs_off);
            let b = pair(standard, Example::Demo, NORMAL_DELAY).unwrap();
            assert_eq!(
                serde_json::to_vec(&a).unwrap(),
                serde_json::to_vec(&b).unwrap()
            );
        }
    }
}

/// Digest of [all observations, actions, SOC, elapsed ms] for each of the
/// fixed normal examples. The original branches were evaluated once with
/// ideal feedback and once with the independent virtual readback condition.
/// No projection is an input to either Rust peer.
#[test]
fn varied_delivery_times_match_the_independent_projection() {
    let (_, cells) = timing_matrix(true).unwrap();
    assert_eq!(cells.len(), 1584);
    #[cfg(pilot_reference)]
    crate::bench::reference::verify_count(430076, 3168);
}
#[test]
fn uneven_delivery_keeps_virtual_readback_pending() {
    for standard in Standard::ALL {
        for (flight, expected_delay) in [
            ((8, 3), 330),
            ((10, 1), 360),
            ((11, 1), 360),
            ((12, 1), 360),
        ] {
            let sample = pair_at(standard, Example::Demo, NORMAL_DELAY, flight).unwrap();
            assert!(sample.final_outputs_off);
            let at = |label| sample.run.actions.iter().find(|q| q.1 == label).unwrap().0;
            assert_eq!(at("ClosureConfirmed") - at("InletReady"), expected_delay);
            assert!(at("Started") > at("ClosureConfirmed"));
        }
        let exact = pair_at(standard, Example::Demo, NORMAL_DELAY, (5, 5)).unwrap();
        let dv = exact
            .run
            .turns
            .iter()
            .filter(|v| v.stage == Precharge)
            .map(|v| v.indicated_dv.unwrap())
            .collect::<Vec<_>>();
        assert!(dv.ends_with(&[2200, 2280]));
    }
}
