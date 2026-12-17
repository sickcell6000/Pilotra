//! Behavioural port of the pinned pyPLC normal PEV/EVSE worker pair.
//!
//! Compare *decisions* made by two type-only lab workers with the separate
//! Rust EXI implementation. No session data, byte representation, adapter,
//! user-selected peer or IO. The clock advances in 30 ms calls. Initial
//! measurement noise is set to zero to make the reference repeatable.
use super::{Run, Scenario};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::collections::BTreeMap;

const TICK_MS: u64 = 30;
const STOP_RESPONSE_TICKS: u64 = 1000u64.div_ceil(TICK_MS);
const BATTERY_DV: u16 = 2300;
const DEMO_TARGET_DV: u16 = 2700;
const DEMO_TARGET_DA: u16 = 100;
const FULL_HALF_PCT: u8 = 196;
// trigger() starts at 1. Each worker call checks *before* incrementing.
const CABLE_CALLS: u64 = 49;
fn first_expired(step: Stage) -> u64 {
    let limit = match step {
        Stage::Parameters | Stage::Demand => 5 * 33,
        Stage::Precharge | Stage::Cable => 30 * 33,
        Stage::Start | Stage::Stop => 6 * 33,
        _ => 66,
    };
    limit + 1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Example {
    Demo,
    DriverStop,
    StationStop,
    WaitForReady,
    LastReady,
    WaitForUserExpired,
    WaitForParamsExpired,
    WaitForCableExpired,
    WaitForLockExpired,
    WaitForInletExpired,
    WaitForClosureExpired,
}
impl Example {
    pub const ALL: [Self; 11] = [
        Self::Demo,
        Self::DriverStop,
        Self::StationStop,
        Self::WaitForReady,
        Self::LastReady,
        Self::WaitForUserExpired,
        Self::WaitForParamsExpired,
        Self::WaitForCableExpired,
        Self::WaitForLockExpired,
        Self::WaitForInletExpired,
        Self::WaitForClosureExpired,
    ];
    pub const fn peer_test(self) -> Option<Scenario> {
        Some(match self {
            Self::Demo => Scenario::Demo,
            Self::DriverStop => Scenario::Normal,
            Self::StationStop => Scenario::StationStop,
            Self::WaitForReady => Scenario::Patient,
            Self::LastReady => return None,
            Self::WaitForUserExpired => Scenario::AuthTimeout,
            Self::WaitForParamsExpired => Scenario::ParameterTimeout,
            Self::WaitForCableExpired => Scenario::CableTimeout,
            Self::WaitForLockExpired => Scenario::LockTimeout,
            Self::WaitForInletExpired => Scenario::PrechargeTimeout,
            Self::WaitForClosureExpired => Scenario::ContactorTimeout,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Ord, PartialOrd)]
pub enum Stage {
    Protocol,
    Session,
    Service,
    Payment,
    Authorize,
    Parameters,
    Cable,
    Precharge,
    Start,
    Demand,
    Stop,
    Welding,
    End,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Decision {
    Pending,
    Accepted,
    Shutdown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Reason {
    AccuFull,
    UserRequested,
    StationRequested,
    PollBudget,
    Lock,
    Precharge,
    Closure,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Turn {
    pub stage: Stage,
    pub request_ms: u64,
    pub reply_ms: u64,
    pub processed_ms: u64,
    pub decision: Decision,
    /// SOC in half-percent units, only for requests carrying battery status.
    pub publication: Option<u8>,
    pub requested_dv: Option<u16>,
    pub requested_da: Option<u16>,
    pub indicated_dv: Option<u16>,
    pub indicated_da: Option<u16>,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ExampleRun {
    pub example: Example,
    pub turns: Vec<Turn>,
    pub votes: BTreeMap<Stage, u16>,
    pub actions: Vec<(u64, &'static str)>,
    pub reason: Reason,
    pub soc_at_stop_half_pct: u8,
    pub final_half_pct: u8,
    pub session_stop_completed: bool,
    pub released: bool,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Copy)]
struct Ask {
    stage: Stage,
    soc: Option<u8>,
    decivolts: Option<u16>,
    deciamps: Option<u16>,
}
#[derive(Debug, Clone, Copy)]
struct Answer {
    decision: Decision,
    voltage: Option<u16>,
    current: Option<u16>,
    latency: u64,
}

struct Vehicle {
    at: Stage,
    closed_at: Option<u64>,
    frozen: Option<u8>,
    locked: bool,
    pilot_c: bool,
}
impl Vehicle {
    fn new() -> Self {
        Self {
            at: Stage::Protocol,
            closed_at: None,
            frozen: None,
            locked: false,
            pilot_c: false,
        }
    }
    fn soc(&self, now: u64) -> u8 {
        self.frozen
            .unwrap_or_else(|| self.closed_at.map_or(40, |t| (40 + now - t).min(200) as u8))
    }
    fn open(&mut self, now: u64) {
        self.frozen = Some(self.soc(now));
        self.closed_at = None;
    }
    fn ask(&self, now: u64) -> Result<Ask> {
        use Stage::*;
        let at = self.at;
        if matches!(at, Cable | Precharge | Start | Demand | Stop) {
            ensure!(self.locked && self.pilot_c)
        }
        if matches!(at, Start | Demand | Stop) {
            ensure!(self.closed_at.is_some())
        }
        if matches!(at, Welding | End) {
            ensure!(self.closed_at.is_none() && !self.pilot_c)
        }
        Ok(Ask {
            stage: at,
            soc: matches!(
                at,
                Parameters | Cable | Precharge | Start | Demand | Stop | Welding
            )
            .then(|| self.soc(now)),
            decivolts: match at {
                Precharge => Some(BATTERY_DV),
                Demand => Some(DEMO_TARGET_DV),
                _ => None,
            },
            deciamps: (at == Demand).then_some(DEMO_TARGET_DA),
        })
    }
}
struct Station {
    expect: Stage,
    polls: BTreeMap<Stage, u16>,
    check_started: Option<u64>,
    target: Option<u16>,
    inlet: u16,
    measured_da: u16,
    now: u64,
    last_soc: u8,
    delivered: bool,
    ended: bool,
}
impl Station {
    fn new() -> Self {
        Self {
            expect: Stage::Protocol,
            polls: BTreeMap::new(),
            check_started: None,
            target: None,
            inlet: 0,
            measured_da: 0,
            now: 0,
            last_soc: 0,
            delivered: false,
            ended: false,
        }
    }

    fn advance(&mut self, now: u64, scenario: Example) {
        if let Some(v) = self.target {
            if scenario != Example::WaitForInletExpired {
                // hardwareInterface.evseMode_physicalVoltageSimulationMainfunction,
                // expressed in tenths of a volt. Sample before applying a new target.
                for _ in self.now..now {
                    self.inlet = self.inlet.max(v / 2);
                    if self.inlet < v - 300 {
                        self.inlet += 20;
                    }
                    if self.inlet < v {
                        self.inlet += 5;
                    }
                }
            }
        }
        self.now = now;
    }

    fn answer(&mut self, now: u64, ask: Ask, example: Example) -> Result<Answer> {
        use Decision::*;
        use Example::*;
        use Stage::*;
        self.advance(now, example);
        let stage = ask.stage;
        let may_stop = self.expect == Demand && stage == Stop;
        let may_start = self.expect == Precharge
            && stage == Start
            && self.target.is_some_and(|v| self.inlet.abs_diff(v) < 100);
        ensure!(
            !self.ended && (stage == self.expect || may_stop || may_start),
            "station phase mismatch {stage:?}"
        );
        if let Some(s) = ask.soc {
            ensure!((self.last_soc..=200).contains(&s));
            self.last_soc = s;
        }
        let n = self.polls.entry(stage).or_default();
        *n += 1;
        let n = *n;
        let mut res = Answer {
            decision: Accepted,
            voltage: None,
            current: None,
            latency: 0,
        };
        self.expect = match stage {
            Protocol => Session,
            Session => Service,
            Service => Payment,
            Payment => Authorize,
            Authorize => {
                let ready = match example {
                    LastReady => 120,
                    WaitForUserExpired => u16::MAX,
                    WaitForReady => 4,
                    _ => 2,
                };
                if n >= ready {
                    Parameters
                } else {
                    res.decision = Pending;
                    Authorize
                }
            }
            Parameters => {
                let ready = match example {
                    LastReady => 60,
                    WaitForParamsExpired => u16::MAX,
                    WaitForReady => 3,
                    _ => 1,
                };
                if n >= ready {
                    Cable
                } else {
                    res.decision = Pending;
                    Parameters
                }
            }
            Cable => {
                let elapsed = now - *self.check_started.get_or_insert(now);
                let ready = match example {
                    LastReady => n >= 61,
                    WaitForCableExpired => false,
                    WaitForReady => n >= 5,
                    _ => elapsed >= CABLE_CALLS,
                };
                if ready {
                    Precharge
                } else {
                    res.decision = Pending;
                    Cable
                }
            }
            Precharge => {
                res.voltage = Some(self.inlet);
                self.target = Some(ask.decivolts.context("precharge target")?);
                Precharge
            }
            Start => {
                ensure!(may_start && !self.delivered);
                // The virtual supply is still in precharge mode until the
                // first demand. A Start ACK does not change its samples.
                self.delivered = true;
                Demand
            }
            Demand => {
                ensure!(self.delivered && ask.decivolts == Some(2700) && ask.deciamps == Some(100));
                // pyPlcWorker advances hardware *before* the application
                // handler. Changing the setpoint cannot update the reading
                // returned in that same tick (first Demand still reads 0 A).
                res.voltage = Some(self.inlet);
                res.current = Some(self.measured_da);
                self.target = None;
                self.inlet = BATTERY_DV;
                self.measured_da = DEMO_TARGET_DA;
                if example == StationStop && n == 8 {
                    res.decision = Shutdown;
                    self.delivered = false
                }
                Demand
            }
            Stop => {
                ensure!(self.delivered);
                self.delivered = false;
                res.latency = STOP_RESPONSE_TICKS;
                Welding
            }
            Welding => {
                ensure!(!self.delivered);
                res.voltage = Some(self.inlet);
                // The simulated welding reply reports voltage only.
                End
            }
            End => {
                self.ended = true;
                End
            }
        };
        Ok(res)
    }
}

/// A single closed transaction. The request, response and consumed-response
/// instants are distinct. A synthetic one-tick hop in each direction models
/// scheduling only. The worker's wait starts when the request is produced.
pub fn reference(example: Example) -> Result<ExampleRun> {
    use Decision::*;
    use Stage::*;
    let mut car = Vehicle::new();
    let mut station = Station::new();
    let mut actions = Vec::new();
    let mut turns = Vec::new();
    let mut counts = BTreeMap::<Stage, u16>::new();
    let mut clock = 0;
    let mut precharge_start = 0;
    let mut reason = None;
    let mut stop_soc = None;
    for _ in 0..1024 {
        let ask = car.ask(clock)?;
        let step = ask.stage;
        let n = counts.entry(step).or_default();
        *n += 1;
        let n = *n;
        let request = clock;
        let reply = station.answer(request + 1, ask, example)?;
        let sent = request + 1 + reply.latency;
        let first_allowed = match step {
            Authorize | Parameters | Cable => 30,
            Precharge if n > 1 => 16,
            _ => 1,
        };
        clock = (sent + 1).max(request + first_allowed);
        ensure!(
            clock - request < first_expired(step),
            "source worker response deadline"
        );
        turns.push(Turn {
            stage: step,
            request_ms: request * TICK_MS,
            reply_ms: sent * TICK_MS,
            processed_ms: clock * TICK_MS,
            decision: reply.decision,
            publication: ask.soc,
            requested_dv: ask.decivolts,
            requested_da: ask.deciamps,
            indicated_dv: reply.voltage,
            indicated_da: reply.current,
        });
        let mut mark = |time: u64, label| actions.push((time * TICK_MS, label));
        if reply.decision == Pending {
            // fsmPev.py checks >=120, >=60 and >60 respectively *after*
            // testing for completion. Ready on the last attempt is valid.
            if match step {
                Authorize => n >= 120,
                Parameters => n >= 60,
                Cable => n > 60,
                _ => anyhow::bail!("unexpected pending"),
            } {
                reason = Some(Reason::PollBudget);
                break;
            }
            continue;
        }
        car.at = match step {
            Protocol => Session,
            Session => Service,
            Service => Payment,
            Payment => Authorize,
            Authorize => Parameters,
            Parameters => {
                car.pilot_c = true;
                mark(clock, "C");
                mark(clock, "LockRequested");
                if example == Example::WaitForLockExpired {
                    clock += 67;
                    reason = Some(Reason::Lock);
                    break;
                }
                clock += 1;
                car.locked = true;
                mark(clock, "Locked");
                Cable
            }
            Cable => {
                precharge_start = clock;
                Precharge
            }
            Precharge => {
                if reply
                    .voltage
                    .context("precharge observation")?
                    .abs_diff(BATTERY_DV)
                    < 100
                {
                    mark(clock, "InletReady");
                    car.closed_at = Some(clock);
                    if example == Example::WaitForClosureExpired {
                        clock += 67;
                        reason = Some(Reason::Closure);
                        break;
                    }
                    clock += 11;
                    mark(clock, "ClosureConfirmed");
                    Start
                } else if clock - precharge_start >= first_expired(Precharge) {
                    reason = Some(Reason::Precharge);
                    break;
                } else {
                    Precharge
                }
            }
            Start => {
                mark(clock, "Started");
                Demand
            }
            Demand => {
                if reply.decision == Shutdown {
                    reason = Some(Reason::StationRequested);
                    mark(clock, "StationStop");
                    break;
                }
                ensure!(reply.current == Some(if n == 1 { 0 } else { DEMO_TARGET_DA }));
                if car.soc(clock) >= FULL_HALF_PCT || (example == Example::DriverStop && n == 8) {
                    reason = Some(if car.soc(clock) >= FULL_HALF_PCT {
                        Reason::AccuFull
                    } else {
                        Reason::UserRequested
                    });
                    stop_soc = Some(car.soc(clock));
                    mark(clock, "StopRequested");
                    Stop
                } else {
                    Demand
                }
            }
            Stop => {
                car.pilot_c = false;
                mark(clock, "B");
                car.open(clock);
                mark(clock, "Opened");
                Welding
            }
            Welding => End,
            End => {
                ensure!(station.ended && car.closed_at.is_none() && !car.pilot_c);
                mark(clock, "SessionStopped");
                clock += 1;
                car.locked = false;
                mark(clock, "Released");
                break;
            }
        }
    }
    let reason = reason.context("reference worker exceeded its tick budget")?;
    let soc_at_stop_half_pct = stop_soc.unwrap_or_else(|| car.soc(clock));
    if !station.ended {
        // Independent supervisor path in the source model. Keep the
        // protected end distinct from a completed SessionStop exchange.
        ensure!(!matches!(reason, Reason::AccuFull | Reason::UserRequested));
        station.delivered = false;
        // The error state runs on the next call to the 30 ms dispatcher.
        // The transition itself has no pilot side-effect.
        clock += 1;
        car.pilot_c = false;
        actions.push((clock * TICK_MS, "B"));
        clock += 67;
        car.open(clock);
        actions.push((clock * TICK_MS, "Opened"));
        clock += 34;
        car.locked = false;
        actions.push((clock * TICK_MS, "Released"));
    }
    let released = !car.locked && !car.pilot_c && !station.delivered && car.closed_at.is_none();
    ensure!(released && counts == station.polls);
    Ok(ExampleRun {
        example,
        turns,
        actions,
        reason,
        votes: counts,
        soc_at_stop_half_pct,
        session_stop_completed: station.ended,
        final_half_pct: car.soc(clock),
        released,
        elapsed_ms: clock * TICK_MS,
    })
}

/// Normalize only the observable request families. This deliberately does not
/// declare equal fields, timers, schema encodings, or identical stop policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Correspondence {
    SameStages,
    DifferentStationStop,
}

pub fn compare_stages(source: &ExampleRun, run: &Run) -> Result<Correspondence> {
    use Stage::*;
    ensure!(
        source.example.peer_test() == Some(run.config.scenario),
        "unrelated comparison"
    );
    let mut a = source.turns.iter().map(|t| t.stage).collect::<Vec<_>>();
    a.dedup();
    let mut b = Vec::new();
    for row in run
        .rows
        .iter()
        .filter(|r| matches!(r.layer, "SAP" | "V2G") && r.from == "EVCC")
    {
        b.push(match row.name.as_str() {
            "supportedAppProtocolReq" => Protocol,
            "SessionSetupReq" => Session,
            "ServiceDiscoveryReq" => Service,
            "ServicePaymentSelectionReq" | "PaymentServiceSelectionReq" => Payment,
            "ContractAuthenticationReq" | "AuthorizationReq" => Authorize,
            "ChargeParameterDiscoveryReq" => Parameters,
            "CableCheckReq" => Cable,
            "PreChargeReq" => Precharge,
            "PowerDeliveryReq" if row.info == "Start" => Start,
            "PowerDeliveryReq" if row.info == "Stop" => Stop,
            "CurrentDemandReq" => Demand,
            "WeldingDetectionReq" => Welding,
            "SessionStopReq" => End,
            _ => anyhow::bail!("unmapped local observation"),
        });
    }
    b.dedup();
    ensure!(source.released && run.power_off && run.pilot_final == "A");
    if source.example == Example::StationStop {
        ensure!(!source.session_stop_completed && run.outcome == super::Outcome::Completed);
        ensure!(
            a.last() == Some(&Demand)
                && b.strip_prefix(a.as_slice()) == Some([Stop, Welding, End].as_slice())
        );
        return Ok(Correspondence::DifferentStationStop);
    }
    ensure!(source.session_stop_completed == (run.outcome == super::Outcome::Completed));
    ensure!(
        a == b,
        "different charging stages for {:?}: {a:?} / {b:?}",
        source.example
    );
    Ok(Correspondence::SameStages)
}

/// Check the 30 ms decision-state projection for all reference examples.
/// These typed numerical fixtures are independent of both Rust sessions.
pub fn verify_decisions() -> Result<usize> {
    let expected: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../../tests/vectors/decisions-b94eac9.json"))?;
    ensure!(
        expected.len() == Example::ALL.len(),
        "incomplete reference coverage"
    );
    let mut count = 0;
    for (e, case) in Example::ALL.into_iter().zip(expected) {
        let r = reference(e)?;
        let expected_turns = case["turns"].as_array().context("missing projection")?;
        ensure!(
            case["example"] == serde_json::json!(e) && expected_turns.len() == r.turns.len(),
            "{e:?}: reference scope or length differs"
        );
        for (i, (a, b)) in r.turns.iter().zip(expected_turns).enumerate() {
            let seen = serde_json::json!([
                a.stage,
                a.request_ms,
                a.reply_ms,
                a.processed_ms,
                a.decision,
                a.publication,
                a.indicated_dv,
                a.indicated_da
            ]);
            ensure!(&seen == b, "{e:?}: decision differs at turn {}", i + 1);
            count += 1;
        }
        ensure!(
            case["actions"] == serde_json::json!(r.actions)
                && case["ms"] == r.elapsed_ms
                && case["soc_end"] == r.final_half_pct,
            "{e:?}: worker actions, duration or final SOC differ"
        );
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::{simulate, Config, Standard};
    use Stage::*;

    #[test]
    fn pinned_normal_control_flow_matches_every_consumed_turn() {
        assert_eq!(verify_decisions().unwrap(), 930);
    }

    #[test]
    fn pinned_upstream_samples_match_each_scalar_rule() {
        const V: &str = include_str!("../../tests/vectors/pyplc-b94eac9.csv");
        let mut car = Vehicle::new();
        car.closed_at = Some(0);
        let mut station = Station::new();
        station.target = Some(2300);
        let mut polls = crate::bench::policy::Polls::default();
        let mut auth = crate::bench::policy::Polls::default();
        let mut n = 0;
        for row in V.lines().skip(1) {
            let c = row
                .split(',')
                .map(|x| x.parse::<u64>().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(c.len(), 6);
            let t = c[0];
            assert_eq!(t, n);
            assert_eq!(u64::from(car.soc(t)), c[1]);
            assert_eq!(car.soc(t) >= FULL_HALF_PCT, c[2] == 1);
            station.advance(t, Example::Demo);
            assert_eq!(u64::from(station.inlet), c[3]);
            assert_eq!(t >= CABLE_CALLS, c[4] == 1);
            assert_eq!(
                polls.ready(
                    Scenario::Demo,
                    crate::bench::policy::Phase::Cable,
                    t * TICK_MS
                ),
                c[4] == 1
            );
            assert_eq!(
                auth.ready(
                    Scenario::Demo,
                    crate::bench::policy::Phase::Authentication,
                    t * TICK_MS
                ),
                c[5] == 1
            );
            n += 1;
        }
        assert_eq!(n, 171);
    }
    #[test]
    fn pinned_connection_levels_and_first_expired_ticks() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/vectors/worker-b94eac9.json")).unwrap();
        let visits = crate::bench::connection::repeated_visits().unwrap();
        assert_eq!(data["connection_levels"], serde_json::json!(visits.levels));
        for (name, stage) in [
            ("ChargeParameterDiscovery", Parameters),
            ("CableCheck", Cable),
            ("PreCharge", Precharge),
            ("PowerDelivery", Start),
            ("PowerDelivery", Stop),
            ("CurrentDemand", Demand),
            ("Other", Session),
        ] {
            assert_eq!(data["first_timeout"][name], first_expired(stage));
        }
    }

    #[test]
    fn full_demo_uses_observations_and_waits_for_the_stop_ack() {
        let r = reference(Example::Demo).unwrap();
        assert_eq!(r.reason, Reason::AccuFull);
        assert!(r.session_stop_completed && r.released && r.soc_at_stop_half_pct >= 196);
        assert_eq!(r.final_half_pct, 200);
        assert_eq!(r.votes[&Authorize], 2);
        assert_eq!(r.votes[&Cable], 3);
        let mut stages = r.turns.iter().map(|t| t.stage).collect::<Vec<_>>();
        stages.dedup();
        assert_eq!(
            stages,
            [
                Protocol, Session, Service, Payment, Authorize, Parameters, Cable, Precharge,
                Start, Demand, Stop, Welding, End
            ]
        );
        let mut volts = r
            .turns
            .iter()
            .filter(|t| t.stage == Precharge)
            .map(|t| t.indicated_dv.unwrap())
            .collect::<Vec<_>>();
        let last = volts.pop().unwrap();
        assert!(
            last.abs_diff(2300) < 100
                && volts.len() > 1
                && volts.windows(2).all(|w| w[0] <= w[1])
                && volts.iter().all(|x| x.abs_diff(2300) >= 100)
        );
        let stop = r.turns.iter().find(|t| t.stage == Stop).unwrap();
        assert_eq!(stop.reply_ms - stop.request_ms, 1050);
        assert!(r
            .actions
            .iter()
            .any(|(ms, name)| *name == "Opened" && *ms == stop.processed_ms));
        let soc = r
            .turns
            .iter()
            .filter_map(|t| t.publication)
            .collect::<Vec<_>>();
        assert!(soc.windows(2).all(|w| w[1] >= w[0]));
        assert_eq!(soc.first(), Some(&40));
    }
    #[test]
    fn user_and_station_stop_are_distinguishable() {
        for (example, normal, reason) in [
            (Example::DriverStop, true, Reason::UserRequested),
            (Example::StationStop, false, Reason::StationRequested),
        ] {
            let r = reference(example).unwrap();
            assert_eq!(r.votes[&Demand], 8);
            assert_eq!(r.reason, reason);
            assert_eq!(r.session_stop_completed, normal);
            assert_eq!(r.votes.contains_key(&End), normal);
            assert_eq!(r.votes.contains_key(&Welding), normal);
            assert!(r.released);
        }
    }
    #[test]
    fn last_permitted_poll_and_expiration_are_separate() {
        let r = reference(Example::LastReady).unwrap();
        assert!(r.session_stop_completed);
        for (example, stage, n) in [
            (Example::WaitForUserExpired, Authorize, 120),
            (Example::WaitForParamsExpired, Parameters, 60),
            (Example::WaitForCableExpired, Cable, 61),
        ] {
            assert_eq!(r.votes[&stage], n);
            let e = reference(example).unwrap();
            assert_eq!(e.reason, Reason::PollBudget);
            assert_eq!(e.votes[&stage], n);
            assert_eq!(e.turns.last().unwrap().stage, stage);
            assert!(!e.session_stop_completed && e.released && !e.votes.contains_key(&Start));
        }
    }
    #[test]
    fn independent_worker_stages_compared_with_both_encoded_streams() {
        for e in Example::ALL {
            let reference = reference(e).unwrap();
            if let Some(s) = e.peer_test() {
                for p in Standard::ALL {
                    let run = simulate(Config::for_case(p, s)).unwrap();
                    let result = compare_stages(&reference, &run).unwrap();
                    assert_eq!(
                        result == Correspondence::SameStages,
                        e != Example::StationStop
                    );
                }
            }
        }
    }
    #[test]
    fn every_mode_restarts_with_its_own_clock_and_battery() {
        let first = reference(Example::Demo).unwrap();
        for e in Example::ALL {
            let r = reference(e).unwrap();
            assert_eq!(r.turns.first().unwrap().request_ms, 0);
            assert!(r
                .turns
                .iter()
                .all(|v| v.request_ms < v.reply_ms && v.reply_ms < v.processed_ms));
            assert!(r
                .turns
                .windows(2)
                .all(|w| w[1].request_ms >= w[0].processed_ms));
            assert!(r.released);
        }
        assert_eq!(first, reference(Example::Demo).unwrap());
    }
}
