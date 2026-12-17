//! Independent 30 ms dispatch for the two existing, isolated Rust endpoints.
//! A sealed test suite: no selectable inputs, frame interface, hardware or
//! adapter. The Python projection and event-jump oracle are consulted only
//! after each run, never by the peers or their virtual environment.
use super::*;
use crate::bench::hardware::Wave;
use crate::bench::{
    evidence, link,
    network::Network,
    upstream::{self, Decision, Example, ExampleRun, Reason, Stage, Turn},
};
use serde::Serialize;
use std::collections::BTreeMap;
mod demo;
mod readings;
pub use readings::reading_study;
mod grid;
use demo::{Demo, ReadingAtReply};
pub use grid::timing_matrix;

pub use sampled::paired_observations;
mod sampled;
use sampled::Readback;

const TICK: u64 = 30;
const NORMAL_DELAY: u64 = 1000;
#[derive(Debug, Serialize)]
pub struct MatchedRun {
    pub standard: Standard,
    pub run: ExampleRun,
    pub link_ms: u64,
    pub documents: usize,
    pub secondary_decodes: usize,
    pub stream_reads: usize,
    pub integrated_mwh: i64,
    pub last_welding_mv: Option<i64>,
    pub final_outputs_off: bool,
    pub unsent_on_timeout: usize,
    pub finish_ms: u64,
    pub ordinary_shutdown: bool,
}

struct Lane<'a, 't> {
    profile: Config,
    ev: &'a mut dyn Machine,
    station: Worker,
    net: Network,
    clock: &'a mut Trace<'t>,
    start: u64,
    plant: Shared,
    inspector: Inspector,
    demo: Demo,
    observations: Vec<Turn>,
    events: Vec<(u64, &'static str)>,
    polls: BTreeMap<Stage, u16>,
    delay_ms: u64,
    flight: (u64, u64),
    discarded: usize,
    readback: Readback,
    due: Option<(u64, bool)>,
    last_b: Option<u64>,
}
impl Lane<'_, '_> {
    fn ms(&self) -> u64 {
        self.clock.now - self.start
    }
    fn mark(&mut self, label: &'static str) {
        self.events.push((self.ms(), label))
    }
    fn wait(&mut self, ticks: u64) -> Result<()> {
        for _ in 0..ticks {
            let mut p = self.plant.borrow_mut();
            self.clock.now += TICK;
            p.advance(self.clock.now);
            ensure!(
                p.violation.is_none(),
                "{:?} at tick {}",
                p.violation,
                self.ms() / TICK
            );
            ensure!(
                !p.enabled || (p.contactors && p.ready()),
                "inconsistent virtual output"
            );
            ensure!(!p.contactors || p.locked, "feedback before lock");
            drop(p);
            if let Some((at, c)) = self.due {
                ensure!(self.clock.now <= at);
                if self.clock.now == at {
                    self.due = None;
                    self.pilot_report(c)?;
                }
            }
        }
        Ok(())
    }
    fn pilot(&mut self, c: bool) -> Result<()> {
        ensure!(self.clock.sensor.context("missing CP model")?.acceptance());
        let changed = self.plant.borrow().c != c;
        self.plant.borrow_mut().c = c;
        self.mark(if c { "C" } else { "B" });
        ensure!(self.due.is_none());
        if changed && !c {
            self.last_b = Some(self.clock.now);
        }
        let ticks = self.readback.station(c);
        if !changed || ticks == 0 {
            self.pilot_report(c)?;
        } else {
            self.due = Some((self.clock.now + ticks * TICK, c));
        }
        Ok(())
    }
    fn pilot_report(&mut self, c: bool) -> Result<()> {
        self.station.event(
            self.clock.now,
            Rx::Pilot(if c {
                Reading::CHARGING
            } else {
                Reading::CONNECTED
            }),
        )
    }
    fn step(&mut self, event: Event) -> Result<evcc_core::session::Step> {
        let step = self.ev.handle(event);
        ensure!(step.end.is_none(), "EVCC setup ended early: {:?}", step.end);
        Ok(step)
    }
    fn outgoing(&self, step: evcc_core::session::Step) -> Result<Vec<u8>> {
        let n = step
            .send
            .with_context(|| format!("no request in {:?}", self.ev.state()))?;
        Ok(self.ev.tx()[..n].to_vec())
    }
    fn consume(&mut self, data: &[u8]) -> Result<evcc_core::session::Step> {
        let mut parts = data.chunks(self.profile.chunk).peekable();
        while let Some(part) = parts.next() {
            self.ev
                .rx_space()
                .get_mut(..part.len())
                .context("local EVCC capacity")?
                .copy_from_slice(part);
            self.clock.reads += 1;
            let step = self.step(Event::Received(part.len()))?;
            if parts.peek().is_none() {
                return Ok(step);
            }
            ensure!(
                step.send.is_none() && step.notice.is_none(),
                "action before message end"
            );
        }
        bail!("empty response")
    }
    fn visit(
        &mut self,
        stage: Stage,
        ask: Vec<u8>,
        precharge_origin: Option<u64>,
    ) -> Result<Option<(ReadingAtReply, Vec<u8>, u16)>> {
        use Stage::*;
        let sap = stage == Protocol;
        let request_ms = self.ms();
        let publication = matches!(
            stage,
            Parameters | Cable | Precharge | Start | Demand | Stop | Welding
        )
        .then(|| self.plant.borrow().half_pct());
        let n = self.polls.entry(stage).or_default();
        *n += 1;
        let n = *n;
        let packet = self
            .net
            .transfer(self.clock.now, true, &ask, self.profile.chunk)?;
        self.inspector
            .observe(self.clock, true, sap, &packet, &self.plant.borrow())?;
        self.clock.sent(format!("{stage:?}"), self.station.state());
        self.wait(self.flight.0)?;
        // In the host scheduling sensitivity study a station report may
        // trail the request by up to two simulated ticks. Only defer the
        // application response. Neither of the stop actions is postponed.
        if stage == Cable || (stage == Welding && self.readback.local_b) {
            if let Some((at, c)) = self.due {
                ensure!(n == 1 && c == (stage == Cable));
                let delay = at.checked_sub(self.clock.now).context("stale fixture")?;
                ensure!(delay.is_multiple_of(TICK));
                ensure!((1..=2).contains(&(delay / TICK)));
                self.wait(delay / TICK)?;
            }
            ensure!(self.due.is_none());
        }
        if let Some(due) = self.station.status.deadline {
            ensure!(due >= self.clock.now, "SECC sequence expired at {stage:?}");
        }
        let response = if sap {
            select(self.profile, &packet)?
        } else {
            self.station.exchange(self.clock, packet)?
        };
        if let Some(err) = self.plant.borrow().violation {
            bail!("{stage:?}: {err}")
        }
        if stage == Stop {
            ensure!(!self.plant.borrow().enabled);
            self.wait(self.delay_ms.div_ceil(TICK))?;
        }
        let reply_ms = self.ms();
        let response = self
            .net
            .transfer(self.clock.now, false, &response, self.profile.chunk)?;
        self.inspector
            .observe(self.clock, false, sap, &response, &self.plant.borrow())?;
        self.clock.sent(format!("{stage:?}"), self.station.state());
        let min_ticks = match stage {
            Authorize | Parameters | Cable => 30,
            Precharge if n >= 2 => 16,
            _ => 1,
        };
        let limit = match stage {
            Parameters | Demand => 165,
            Precharge | Cable => 990,
            Start | Stop => 198,
            _ => 66,
        };
        if stage == Precharge {
            // The overall budget runs from cable completion. During its
            // 15 delayed calls the source does not even check for expiry.
            // On the first eligible call dispatch wins an exact tie. A later
            // reply exists on the bench but never reaches the EV controller.
            let expired = precharge_origin.context("precharge clock")? + 991 * TICK;
            let checked = expired.max(request_ms + min_ticks * TICK);
            if reply_ms + self.flight.1 * TICK > checked {
                ensure!(checked >= reply_ms && (checked - reply_ms).is_multiple_of(TICK));
                self.wait((checked - reply_ms) / TICK)?;
                return Ok(None);
            }
        }
        // The reply arrives after the return leg and can queue until dispatch.
        self.wait(self.flight.1)?;
        while self.ms() - request_ms < min_ticks * TICK {
            self.wait(1)?;
        }
        ensure!(
            (self.ms() - request_ms) / TICK <= limit,
            "{stage:?} response deadline"
        );
        if sap {
            self.station
                .event(self.clock.now, Rx::Connected { secured: false })?;
            self.station
                .event(self.clock.now, Rx::Pilot(Reading::CONNECTED))?;
        }
        let answer = self.demo.read(self.profile.standard, stage, &response)?;
        let (requested_dv, requested_da) = match stage {
            // The station validates the decoded value against the fixed pack
            // before updating its simulated ramp.
            Precharge => (self.plant.borrow().observed_precharge_request(), None),
            Demand => {
                let item = self
                    .clock
                    .ledger
                    .requests
                    .last()
                    .context("unobserved demand")?;
                ensure!(
                    item.ms == self.start + request_ms
                        && item.target_mv % 100 == 0
                        && item.target_ma % 100 == 0
                );
                (
                    Some((item.target_mv / 100).try_into()?),
                    Some((item.target_ma / 100).try_into()?),
                )
            }
            _ => (None, None),
        };
        self.observations.push(Turn {
            stage,
            request_ms,
            reply_ms,
            processed_ms: self.ms(),
            decision: answer.verdict,
            publication,
            requested_dv,
            requested_da,
            indicated_dv: answer.dv,
            indicated_da: answer.da,
        });
        Ok(Some((answer, response, n)))
    }
    fn drive(mut self, example: Example) -> Result<MatchedRun> {
        use Stage::*;
        let initial = self.step(Event::Pilot(Reading::CONNECTED))?;
        ensure!(initial.send.is_none());
        let initial = self.step(Event::Start { secured: false })?;
        let mut ask = self.outgoing(initial)?;
        let mut stage = Protocol;
        let mut precharging = None;
        let mut stop = None;
        let mut normal = false;
        let mut stop_at = None;
        let mut late = 0;
        for _ in 0..1024 {
            let Some((v, response, n)) = self.visit(stage, ask, precharging)? else {
                ensure!(stage == Precharge);
                late += 1;
                stop = Some(Reason::Precharge);
                break;
            };
            if stage < Start {
                // The clocked controller owns deadlines in this lane. Reissue
                // polling requests immediately on the *processing* tick, never
                // when the answer first arrived in the queue.
                if v.verdict == Decision::Pending
                    && match stage {
                        Authorize => n >= 120,
                        Parameters => n >= 60,
                        Cable => n > 60,
                        _ => bail!("unexpected pending"),
                    }
                {
                    stop = Some(Reason::PollBudget);
                    break;
                }
                let mut step = self.consume(&response)?;
                if let Some(notice) = step.notice {
                    match notice {
                        Notice::ControlPilot(ControlPilot::C) => {
                            ensure!(stage == Parameters && v.verdict == Decision::Accepted);
                            self.pilot(true)?;
                            self.mark("LockRequested");
                            if example == Example::WaitForLockExpired {
                                self.wait(67)?;
                                stop = Some(Reason::Lock);
                                break;
                            }
                            self.wait(1)?;
                            self.plant.borrow_mut().locked = true;
                            self.mark("Locked");
                            // The reference lock tick is unchanged. A new C
                            // sample can be later and is a separate event.
                            self.wait(self.readback.car_c.saturating_sub(1))?;
                            step = self.step(Event::Pilot(Reading::CHARGING))?;
                        }
                        Notice::CloseContactors => {
                            ensure!(
                                stage == Precharge
                                    && v.dv.context("missing precharge")?.abs_diff(2300) < 100
                            );
                            self.mark("InletReady");
                            self.plant.borrow_mut().begin_feedback_wait();
                            // The earliest possible confirmation follows ten
                            // delayed dispatches. An asymmetric flight may
                            // leave the virtual plant unsettled at that tick.
                            // Treat absent feedback as pending until expiry.
                            let since = self.ms();
                            self.wait(11)?;
                            while (example == Example::WaitForClosureExpired
                                || !self.plant.borrow().ready())
                                && self.ms() - since < 67 * TICK
                            {
                                self.wait(1)?;
                            }
                            if self.ms() - since >= 67 * TICK {
                                stop = Some(Reason::Closure);
                                break;
                            }
                            ensure!(self.plant.borrow().ready(), "unstable virtual plant");
                            self.plant.borrow_mut().close();
                            self.mark("ClosureConfirmed");
                            step = self.step(Event::ContactorsClosed)?;
                        }
                        Notice::CableChecked => {
                            ensure!(stage == Cable);
                            precharging = Some(self.ms());
                        }
                        n @ Notice::SessionSetUp { .. } => self.demo.started(n)?,
                        _ => {}
                    }
                }
                ask = self.outgoing(step)?;
                if v.verdict == Decision::Pending {
                    continue;
                }
                stage = match stage {
                    Protocol => Session,
                    Session => Service,
                    Service => Payment,
                    Payment => Authorize,
                    Authorize => Parameters,
                    Parameters => Cable,
                    Cable => {
                        ensure!(precharging.is_some());
                        Precharge
                    }
                    Precharge => {
                        if self.plant.borrow().contactors {
                            Start
                        } else if self.ms() - precharging.context("no cable result")? > 990 * TICK {
                            // As in fsmPev, the retry is constructed before the
                            // phase timeout is tested. It is never consumed.
                            self.discarded += 1;
                            stop = Some(Reason::Precharge);
                            break;
                        } else {
                            Precharge
                        }
                    }
                    _ => bail!("unexpected setup result"),
                };
                continue;
            }
            // The DC worker uses the status in the decoded response. A
            // station stop follows pyPLC's protected path, not SessionStop.
            stage = match stage {
                Start => {
                    ensure!(self.plant.borrow().enabled && v.verdict == Decision::Accepted);
                    self.mark("Started");
                    Demand
                }
                Demand => {
                    if v.verdict == Decision::Shutdown {
                        self.mark("StationStop");
                        stop = Some(Reason::StationRequested);
                        break;
                    }
                    ensure!(
                        matches!(v.dv, Some(2300..=2329))
                            && v.da == Some(if n == 1 { 0 } else { 100 }),
                        "feedback divergence"
                    );
                    let soc = self.plant.borrow().half_pct();
                    if soc >= 196 || (example == Example::DriverStop && n == 8) {
                        stop_at = Some(soc);
                        stop = Some(if soc >= 196 {
                            Reason::AccuFull
                        } else {
                            Reason::UserRequested
                        });
                        self.mark("StopRequested");
                        Stop
                    } else {
                        Demand
                    }
                }
                Stop => {
                    ensure!(!self.plant.borrow().enabled);
                    self.pilot(false)?;
                    self.plant.borrow_mut().open();
                    self.mark("Opened");
                    // Never delay opening. Only the subsequent diagnostic
                    // message can wait for observation of the return to B.
                    if self.readback.wait_for_b {
                        self.wait(self.readback.car_b)?;
                    }
                    Welding
                }
                Welding => {
                    ensure!(self.plant.borrow().off());
                    // The source sends SessionStop after a welding reading.
                    // Preserve that reading as unresolved evidence, never as
                    // permission to release a real lock or energize equipment.
                    ensure!(v.dv.is_some());
                    End
                }
                End => {
                    ensure!(
                        self.station.state() == "Stopped"
                            && self.inspector.closed()
                            && matches!(
                                self.station.status.ended,
                                Some(Ended::Stopped(evse_core::common::Stop::Terminate))
                            ),
                        "incomplete SessionStop: {}",
                        self.station.state()
                    );
                    self.mark("SessionStopped");
                    normal = true;
                    break;
                }
                _ => bail!("unexpected charge loop result"),
            };
            ask = self
                .demo
                .next(self.profile.standard, stage, &self.plant.borrow())?;
        }
        let reason = stop.context("no controlled end")?;
        let soc_at_stop_half_pct = stop_at.unwrap_or_else(|| self.plant.borrow().half_pct());
        if normal {
            ensure!(matches!(reason, Reason::AccuFull | Reason::UserRequested));
            self.wait(1)?;
        } else {
            ensure!(!matches!(reason, Reason::AccuFull | Reason::UserRequested));
            self.plant.borrow_mut().clear_output();
            self.wait(1)?;
            self.pilot(false)?;
            self.wait(67)?;
            self.plant.borrow_mut().open();
            self.mark("Opened");
            self.wait(34)?;
        }
        ensure!(self.plant.borrow().off() && !self.plant.borrow().c);
        ensure!(self.due.is_none());
        if let Some(t) = self.last_b {
            ensure!(self.clock.now >= t + self.readback.car_b * TICK);
        }
        self.plant.borrow_mut().locked = false;
        self.mark("Released");
        let elapsed_ms = self.ms();
        self.net.close(self.clock, normal)?;
        let p = self.plant.borrow();
        let released = p.off() && !p.c && !p.locked && p.violation.is_none();
        ensure!(released);
        ensure!(self.clock.frames == (self.observations.len() + late) * 2);
        ensure!(self.clock.ledger.requests.len() == self.clock.ledger.replies.len());
        ensure!(self.clock.ledger.external_payment);
        ensure!(self.clock.ledger.residual_mv.len() == usize::from(normal));
        ensure!(self.station.status.demands == self.polls.get(&Demand).copied().unwrap_or(0));
        Ok(MatchedRun {
            standard: self.profile.standard,
            link_ms: self.start,
            stream_reads: self.clock.reads,
            documents: self.clock.frames,
            secondary_decodes: self.clock.checks,
            integrated_mwh: p.energy_mwh(),
            last_welding_mv: self.clock.ledger.residual_mv.last().copied(),
            final_outputs_off: released,
            unsent_on_timeout: self.discarded,
            finish_ms: self.clock.now,
            ordinary_shutdown: normal,
            run: ExampleRun {
                example,
                turns: self.observations,
                votes: self.polls,
                actions: self.events,
                reason,
                soc_at_stop_half_pct,
                final_half_pct: p.half_pct(),
                session_stop_completed: normal,
                released,
                elapsed_ms,
            },
        })
    }
}
fn pair(standard: Standard, example: Example, delay_ms: u64) -> Result<MatchedRun> {
    pair_at(standard, example, delay_ms, (1, 1))
}
fn pair_at(
    standard: Standard,
    example: Example,
    delay_ms: u64,
    flight: (u64, u64),
) -> Result<MatchedRun> {
    pair_with_readings(standard, example, delay_ms, flight, Wave::Zero)
}
fn pair_with_readings(
    standard: Standard,
    example: Example,
    delay_ms: u64,
    flight: (u64, u64),
    wave: Wave,
) -> Result<MatchedRun> {
    pair_with_clock(
        standard,
        example,
        delay_ms,
        flight,
        wave,
        Readback::default(),
    )
}
fn pair_with_clock(
    standard: Standard,
    example: Example,
    delay_ms: u64,
    flight: (u64, u64),
    wave: Wave,
    readback: Readback,
) -> Result<MatchedRun> {
    let profile = Config::for_case(standard, Scenario::Demo);
    let mut log = Trace {
        sensor: Some(evidence::reference(false)?),
        ..Trace::default()
    };
    ensure!(link::connect(&mut log, profile)?.is_none(), "model link");
    let mut net = Network::new()?;
    link::discover(&mut log, &mut net, false)?;
    let start = log.now;
    let mut model = Plant::new(profile);
    model.advance(start);
    model.model_worker(example, wave);
    let plant = Shared::new(model);
    let car = Car(plant.clone());
    let (mut rx, mut tx, mut arena) = (vec![0; BUFFER], vec![0; BUFFER], vec![0; 65536]);
    let mem = Buffers {
        rx: &mut rx,
        tx: &mut tx,
        arena: &mut arena,
    };
    // Polling and response expiry are dispatched by the source clock above.
    let mut ev: Box<dyn Machine + '_> = match standard {
        Standard::Din => Box::new(evcc_core::din::Session::new(
            evcc_core::din::Config {
                precharge_tolerance_v: 10,
                poll_interval_ms: 0,
                ..evcc_core::din::Config::DIN
            },
            car,
            NoLog,
            mem,
        )),
        Standard::Iso2 => Box::new(evcc_core::iso2::Session::new(
            evcc_core::iso2::Config {
                precharge_tolerance_v: 10,
                poll_interval_ms: 0,
                ..evcc_core::iso2::Config::ISO2_DC
            },
            car,
            NoLog,
            mem,
        )),
    };
    let lane = Lane {
        profile,
        ev: ev.as_mut(),
        station: Worker::new(profile, plant.clone())?,
        net,
        clock: &mut log,
        start,
        plant,
        inspector: Inspector::new(standard),
        demo: Demo::default(),
        observations: Vec::new(),
        events: Vec::new(),
        polls: BTreeMap::new(),
        delay_ms,
        flight,
        discarded: 0,
        readback,
        due: None,
        last_b: None,
    };
    lane.drive(example)
}
pub fn compatible_pairs() -> Result<Vec<MatchedRun>> {
    let mut runs = Vec::new();
    for standard in Standard::ALL {
        for example in Example::ALL {
            let got = pair(standard, example, NORMAL_DELAY)
                .with_context(|| format!("{standard:?} / {example:?}"))?;
            let expected = upstream::reference(example)?;
            ensure!(
                got.run.turns.len() == expected.turns.len(),
                "{standard:?} {example:?}: turns {} vs {}",
                got.run.turns.len(),
                expected.turns.len()
            );
            for (key, (a, b)) in got.run.turns.iter().zip(&expected.turns).enumerate() {
                ensure!(
                    a == b,
                    "{standard:?} {example:?} turn {key} mismatch: {a:?} / {b:?}"
                );
            }
            ensure!(
                got.run.actions == expected.actions,
                "{standard:?} {example:?} actions {:?} vs {:?}",
                got.run.actions,
                expected.actions
            );
            ensure!(
                got.run == expected,
                "{standard:?} {example:?} conclusion differs: {:?} / {} / {}",
                got.run.reason,
                got.run.final_half_pct,
                got.run.elapsed_ms
            );
            runs.push(got);
        }
    }
    ensure!(
        upstream::verify_decisions()? * 2 == runs.iter().map(|v| v.run.turns.len()).sum::<usize>()
    );
    Ok(runs)
}

#[cfg(test)]
mod regressions;

#[test]
fn decoded_pair_parity() {
    let list = compatible_pairs().unwrap_or_else(|e| panic!("{e:#}"));
    assert_eq!(list.len(), 22);
    assert_eq!(list.iter().map(|v| v.documents).sum::<usize>(), 3720);
    for item in &list {
        assert_eq!(
            item.unsent_on_timeout,
            usize::from(item.run.example == Example::WaitForInletExpired)
        );
        assert_eq!(
            item.last_welding_mv,
            item.ordinary_shutdown.then_some(230000)
        );
    }
}
