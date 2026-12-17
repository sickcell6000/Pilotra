//! Acceptance is checked against observed peer messages, not the chosen run length.
use super::{Outcome, Run, Scenario, Standard};
use anyhow::{ensure, Result};
pub(super) fn verify(run: &Run) -> Result<()> {
    super::ledger::reconcile(run)?;
    // Independent regression oracle for B1. The expected classification is
    // stored separately from ngspice output, including delayed disconnect.
    let nominal = match run.circuit {
        "nominal" | "low-rails" | "high-rails" | "cext-0.2n" | "cext-0.5n" | "cext-1n"
        | "cext-3n" | "cext-4n" | "cext-5n" | "cext-6n" | "cext-7n" | "cext-8n" => true,
        "cext-9n" | "cext-10n" | "cext-12n" | "cext-15n" | "cext-20n" | "cext-33n" | "cext-47n"
        | "diode-bypass" | "cp-short" | "open-load" | "low-negative" | "wrong-bias" => false,
        _ => anyhow::bail!("unexpected B1 case"),
    };
    let expected = match run.config.scenario {
        Scenario::Normal if !nominal => Outcome::PilotOutOfRange,
        Scenario::Normal
        | Scenario::SdpRetry
        | Scenario::StationStop
        | Scenario::Limited
        | Scenario::Custom
        | Scenario::TargetSoc
        | Scenario::Demo
        | Scenario::Immediate
        | Scenario::Patient
        | Scenario::Feedback
        | Scenario::Taper
        | Scenario::Derating
        | Scenario::Ramp
        | Scenario::Full => Outcome::Completed,
        Scenario::Denied => Outcome::AuthorizationDenied,
        Scenario::CableRejected => Outcome::CableCheckFailed,
        Scenario::Timeout
        | Scenario::AuthTimeout
        | Scenario::ParameterTimeout
        | Scenario::CableTimeout
        | Scenario::LockTimeout
        | Scenario::PrechargeTimeout
        | Scenario::ContactorTimeout => Outcome::TimedOut,
        Scenario::NoCommon => Outcome::NoProtocol,
        Scenario::HeavyCp => Outcome::PilotOutOfRange,
        Scenario::Unplug => Outcome::PilotLost,
        Scenario::NoLink => Outcome::NoLink,
    };
    ensure!(
        run.outcome == expected,
        "expected {expected}, observed {} / {} / {}",
        run.outcome,
        run.evcc_end,
        run.secc_end
    );
    ensure!(run.power_off && run.pilot_final == "A", "unclean end");
    ensure!(
        run.rows.windows(2).all(|w| w[1].ms >= w[0].ms),
        "non-monotonic log"
    );
    let named = |name: &str| run.rows.iter().filter(|r| r.name == name).count();
    ensure!(
        run.rows
            .first()
            .is_some_and(|r| r.layer == "CP" && r.name == "A" && r.ms == 0)
            && run
                .rows
                .last()
                .is_some_and(|r| r.layer == "CP" && r.name == "A" && r.ms == run.elapsed_ms)
            && named("PowerOff") == 1
            && named("Locked") == named("Unlocked"),
        "missing pilot or shutdown evidence"
    );
    let app: Vec<_> = run
        .rows
        .iter()
        .filter(|r| matches!(r.layer, "V2G" | "SAP"))
        .collect();
    ensure!(
        app.len() == run.v2g_frames
            && app
                .iter()
                .map(|r| r.bytes.div_ceil(run.config.chunk))
                .sum::<usize>()
                == run.stream_reads,
        "incorrect application byte count or read count"
    );
    ensure!(
        run.samples.len() == named("CurrentDemandRes"),
        "missing or extra meter reading"
    );
    ensure!(
        run.station_ms.len() == app.len().div_ceil(2),
        "wrong station decision count"
    );
    for (i, pair) in app.chunks(2).enumerate() {
        let (before, after) = run.schedule.cost(i);
        ensure!(
            run.station_ms[i] == pair[0].ms + before,
            "incorrect station time"
        );
        ensure!(
            pair.iter()
                .all(|row| row.state.is_some_and(|i| i < run.states.len())),
            "missing application state"
        );
        let request = pair[0];
        ensure!(
            request.from == "EVCC"
                && request.to == "SECC"
                && request.bytes > 8
                && request.name.ends_with("Req"),
            "incorrect request"
        );
        if let Some(reply) = pair.get(1) {
            ensure!(
                reply.from == "SECC"
                    && reply.to == "EVCC"
                    && reply.bytes > 8
                    && reply.layer == request.layer
                    && reply.name.strip_suffix("Res") == request.name.strip_suffix("Req")
                    && reply.ms == run.station_ms[i] + after,
                "request and reply mismatch"
            );
        } else {
            ensure!(
                run.config.scenario == Scenario::Timeout && request.name == "CurrentDemandReq",
                "missing reply"
            );
        }
    }
    if run.config.scenario != Scenario::Timeout {
        ensure!(
            run.samples.last().map_or(0, |s| s.energy_mwh) == run.total_mwh,
            "meter and model totals differ"
        );
    }
    if matches!(expected, Outcome::PilotOutOfRange | Outcome::NoLink) {
        ensure!(
            run.v2g_frames == 0
                && named("SECCDiscoveryReq") == 0
                && named("Established") == 0
                && named("ContactorsClosed") == 0
                && run.independent_decodes == 0,
            "progress past an unavailable link"
        );
        return Ok(());
    }
    ensure!(
        named("LinkReady") == 1
            && named("SECCDiscoveryRes") == 1
            && named("Established") == 1
            && named("CM_SLAC_PARM.CNF") == 1
            && named("CM_START_ATTEN_CHAR.IND") == 3
            && named("CM_MNBC_SOUND.IND") == 10
            && named("CM_ATTEN_CHAR.RSP") == 1
            && named("CM_SLAC_MATCH.CNF") == 1
            && named("supportedAppProtocolReq") == 1
            && named("NetworkSummary") == 1
            && named("Closed") == 1,
        "link missing"
    );
    ensure!(
        named("SECCDiscoveryReq") == 1 + usize::from(run.config.scenario == Scenario::SdpRetry),
        "discovery count"
    );
    ensure!(
        run.independent_decodes
            == if run.config.standard == Standard::Iso2 {
                run.v2g_frames
            } else {
                2
            },
        "missing independent EXI checks"
    );
    if expected != Outcome::Completed {
        ensure!(
            named("FailClosed") == 1
                && named("Abort")
                    == usize::from(matches!(expected, Outcome::PilotLost | Outcome::TimedOut))
                && named("Abort") + named("FIN") == 1,
            "missing shutdown after non-completion"
        );
        if !matches!(run.config.scenario, Scenario::Unplug | Scenario::Timeout) {
            ensure!(
                run.total_mwh == 0
                    && named("ContactorsClosed") == 0
                    && named("DeliveryStarted") == 0
                    && named("PowerDeliveryReq") == 0,
                "premature virtual delivery"
            );
        }
        if run.config.scenario == Scenario::Unplug {
            ensure!(
                named("DeliveryStarted") == 1
                    && run.samples.len() == 1
                    && named("A") == 3
                    && run.evcc_end.contains("PilotFault")
                    && run.secc_end.contains("Emergency"),
                "pilot loss was not observed by both peers"
            );
        }
        if matches!(
            run.config.scenario,
            Scenario::CableRejected | Scenario::PrechargeTimeout | Scenario::ContactorTimeout
        ) {
            ensure!(
                named("Locked") == 1
                    && named("ContactorsClosed") == 0
                    && named("PowerDeliveryReq") == 0
                    && run.samples.is_empty(),
                "unexpected simulated delivery after physical condition failed"
            );
        }
        let blocked = match run.config.scenario {
            Scenario::AuthTimeout => Some((
                "ContractAuthenticationRes",
                "AuthorizationRes",
                "ChargeParameterDiscoveryReq",
            )),
            Scenario::ParameterTimeout => Some((
                "ChargeParameterDiscoveryRes",
                "ChargeParameterDiscoveryRes",
                "LockRequested",
            )),
            Scenario::CableTimeout => Some(("CableCheckRes", "CableCheckRes", "PreChargeReq")),
            _ => None,
        };
        if let Some((din, iso, next)) = blocked {
            let name = if run.config.standard == Standard::Din {
                din
            } else {
                iso
            };
            ensure!(
                named(name) > 1
                    && named(next) == 0
                    && run
                        .rows
                        .iter()
                        .filter(|r| r.name == name)
                        .all(|r| r.info.ends_with("Ongoing")),
                "unexpected progress through a pending decision"
            );
        }
        if run.config.scenario == Scenario::CableRejected {
            ensure!(
                named("CableCheckRes") == 2 && named("PreChargeReq") == 0,
                "unexpected precharge after cable rejection"
            );
        }
        if run.config.scenario == Scenario::PrechargeTimeout {
            ensure!(
                named("PreChargeReq") > 3 && named("ClosureRequested") == 0,
                "unexpected closure after partial charge"
            );
        }
        if run.config.scenario == Scenario::ContactorTimeout {
            ensure!(
                named("ClosureRequested") == 1 && named("Sequence") == 1,
                "missing contactor feedback test"
            );
        }
        if run.config.scenario == Scenario::LockTimeout {
            ensure!(
                named("LockRequested") == 1
                    && named("Sequence") == 1
                    && named("Locked") == 0
                    && named("CableCheckReq") == 0,
                "missing lock must hold the pilot in B"
            );
        }
        if run.config.scenario == Scenario::Timeout {
            ensure!(
                named("Response") == 1
                    && named("LinkStalled") == 1
                    && named("CurrentDemandRes") == 0
                    && run.total_mwh > 0,
                "expected current response timeout"
            );
        }
        if expected == Outcome::NoProtocol {
            ensure!(run.v2g_frames == 2, "setup after failed negotiation")
        }
        if expected == Outcome::AuthorizationDenied {
            ensure!(
                named("CableCheckReq") == 0 && named("PowerDeliveryReq") == 0,
                "delivery after denial"
            )
        }
        return Ok(());
    }
    let actual: Vec<_> = run
        .rows
        .iter()
        .filter(|r| r.layer == "V2G" && r.from == "EVCC")
        .map(|r| r.name.as_str())
        .collect();
    let (payment, auth) = match run.config.standard {
        Standard::Din => ("ServicePaymentSelectionReq", "ContractAuthenticationReq"),
        Standard::Iso2 => ("PaymentServiceSelectionReq", "AuthorizationReq"),
    };
    let mut order = vec!["SessionSetupReq", "ServiceDiscoveryReq", payment];
    // Derive the first eligible poll from the times at the SECC, independently
    // of the policy's counters. Different host schedules can change the count.
    let mode = run.config.scenario;
    let attempts = |name: &str| {
        app.chunks(2)
            .zip(&run.station_ms)
            .filter_map(|(pair, ms)| (pair[0].name == name).then_some(*ms))
            .collect::<Vec<_>>()
    };
    let (wait_auth, wait_offer, wait_cable) = match mode {
        Scenario::Immediate => (0, 0, 0),
        Scenario::Patient => (1000, 600, 2000),
        Scenario::Demo => (1, 0, 1470),
        _ => (1, 0, 1),
    };
    for (request, wait) in [
        (auth, wait_auth),
        ("ChargeParameterDiscoveryReq", wait_offer),
        ("CableCheckReq", wait_cable),
    ] {
        let polls = attempts(request);
        let (last, earlier) = polls
            .split_last()
            .ok_or_else(|| anyhow::anyhow!("missing {request}"))?;
        let deadline = polls[0] + wait;
        ensure!(
            *last >= deadline && earlier.iter().all(|t| *t < deadline),
            "missed first ready {request}"
        );
        let name = request.trim_end_matches("Req").to_string() + "Res";
        for (i, response) in run.rows.iter().filter(|x| x.name == name).enumerate() {
            ensure!(
                response.info
                    == if i < earlier.len() {
                        "Ok / Ongoing"
                    } else {
                        "Ok / Finished"
                    },
                "unexpected decision for {name}: {}",
                response.info
            );
        }
        order.extend(std::iter::repeat_n(request, polls.len()));
    }
    let polls = attempts("PreChargeReq");
    let (last, earlier) = polls
        .split_last()
        .ok_or_else(|| anyhow::anyhow!("no precharge"))?;
    let settle = if mode == Scenario::Ramp {
        1200
    } else {
        u64::from(run.config.equipment.pack_v)
    };
    ensure!(
        *last >= polls[0] + settle && earlier.iter().all(|t| *t < polls[0] + settle),
        "closure does not coincide with simulated voltage settling"
    );
    order.extend(std::iter::repeat_n("PreChargeReq", polls.len()));
    order.push("PowerDeliveryReq");
    let loops = if run.config.scenario.until_target() {
        let (last, earlier) = run
            .samples
            .split_last()
            .ok_or_else(|| anyhow::anyhow!("missing SOC samples"))?;
        let target = match mode {
            Scenario::Full => 16_000_000,
            Scenario::Taper => 40_000,
            _ => 10_000,
        };
        if mode == Scenario::Demo {
            ensure!(
                named("TargetReached") == 1
                    && last.soc_percent >= 98
                    && earlier.iter().all(|s| s.soc_percent < 98)
                    && last.energy_mwh < 10_000
                    && last.energy_mwh > 0,
                "wrong demo termination or fictitious energy"
            );
        } else {
            ensure!(
                named("TargetReached") == 1
                    && last.soc_percent == 80
                    && last.energy_mwh >= target
                    && earlier
                        .iter()
                        .all(|s| s.soc_percent < 80 && s.energy_mwh <= target),
                "wrong energy stop point"
            );
        }
        run.samples.len()
    } else {
        usize::from(run.config.cycles)
    };
    order.extend(std::iter::repeat_n("CurrentDemandReq", loops));
    order.push("PowerDeliveryReq");
    order.extend(std::iter::repeat_n(
        "WeldingDetectionReq",
        if mode == Scenario::Feedback { 3 } else { 1 },
    ));
    order.push("SessionStopReq");
    ensure!(
        actual == order,
        "unexpected DC request order ({})",
        run.config.standard.name()
    );
    ensure!(
        run.v2g_frames == 2 * (actual.len() + 1),
        "unpaired requests"
    );
    ensure!(run.samples.len() == loops, "meter sample count");
    let plant = run.config.equipment;
    let limit = i64::from(plant.vehicle_a.min(plant.station_a)) * 1000;
    for (index, m) in run.samples.iter().enumerate() {
        let last = if index == 0 {
            0
        } else {
            run.samples[index - 1].milliamps
        };
        ensure!(
            m.millivolts == i64::from(plant.pack_v) * 1000
                && (1..=limit.min(last + 15_000)).contains(&m.milliamps),
            "meter out of model"
        );
        if !matches!(mode, Scenario::Taper | Scenario::Derating) {
            ensure!(
                m.milliamps == limit.min(15_000 * (index as i64 + 1)),
                "incorrect current trajectory"
            );
        }
    }
    ensure!(
        run.samples
            .windows(2)
            .all(|w| w[1].energy_mwh >= w[0].energy_mwh && w[1].ms > w[0].ms),
        "meter monotonicity"
    );
    if run.config.scenario == Scenario::Limited {
        ensure!(
            run.samples.iter().all(|m| m.milliamps <= 24000),
            "exceeded current offer"
        );
    }
    let delivery: Vec<_> = run
        .rows
        .iter()
        .filter(|r| r.name == "PowerDeliveryReq")
        .map(|r| r.info.as_str())
        .collect();
    ensure!(delivery == ["Start", "Stop"], "missing normal stop");
    ensure!(
        run.evcc_end == "Completed"
            && run.secc_end == "Stopped(Terminate)"
            && named("FailClosed") == 0,
        "peer did not reach normal end"
    );
    let cp: Vec<_> = run
        .rows
        .iter()
        .filter(|r| r.layer == "CP")
        .map(|r| r.name.as_str())
        .collect();
    ensure!(cp == ["A", "B", "C", "B", "A"], "unexpected pilot sequence");
    let mut progress = run.rows.iter();
    for event in [
        "Authorized",
        "LockRequested",
        "Locked",
        "CableChecked",
        "ClosureRequested",
        "ContactorsClosed",
        "DeliveryStarted",
        "CurrentDemandRes",
        "CurrentZero",
        "ContactorsOpened",
        "WeldingDetectionRes",
        "SessionStopRes",
        "Unlocked",
        "FIN",
        "PowerOff",
    ] {
        ensure!(
            progress.any(|r| r.name == event),
            "out-of-order confirmation: {event}"
        );
    }
    let station = run.config.scenario == Scenario::StationStop;
    ensure!(
        named("LocalStop") == usize::from(!station && !run.config.scenario.until_target())
            && run
                .rows
                .iter()
                .filter(|r| r.name == "CurrentDemandRes" && r.info.contains("EvseShutdown"))
                .count()
                == usize::from(station),
        "wrong stop origin"
    );
    ensure!(
        named("Locked") == 1 && named("Unlocked") == 1 && named("FIN") == 1,
        "incomplete connector or stream lifecycle"
    );
    Ok(())
}
