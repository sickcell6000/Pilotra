//! Event-driven, closed loop. The only byte source for a receiver is its peer in this invocation.
use super::{
    hardware::{Car, Plant, Shared, Station},
    messages::{select, Inspector},
    Config, End, Outcome, Sample, Scenario, Standard, Trace,
};
use anyhow::{anyhow, bail, ensure, Context, Result};
use control_pilot::{Pwm, Reading, State};
use evcc_core::{
    log::NoLog,
    machine::Machine,
    session::{Buffers, ControlPilot, EndReason, Event, Notice},
    Timer, TimerCmd,
};
use evse_core::{
    common::{Ended, Stop},
    din, iso2, Event as Rx, Step as Reply, TimerCmd as StationTimer,
};
use std::collections::VecDeque;

pub(super) mod compat;
const BUFFER: usize = 16384;
#[derive(Default)]
pub(super) struct Deadlines(Vec<(Timer, u64)>);
impl Deadlines {
    pub fn update(&mut self, now: u64, cmd: TimerCmd) {
        let timer = match cmd {
            TimerCmd::Arm { timer, .. } | TimerCmd::Cancel(timer) => timer,
        };
        self.0.retain(|(k, _)| *k != timer);
        if let TimerCmd::Arm { ms, .. } = cmd {
            self.0.push((timer, now + u64::from(ms)))
        }
    }
    pub fn next(&self) -> Option<(Timer, u64)> {
        self.0.iter().min_by_key(|(_, time)| *time).copied()
    }
    pub fn take(&mut self) -> Option<(Timer, u64)> {
        let (timer, due) = self.next()?;
        self.update(due, TimerCmd::Cancel(timer));
        Some((timer, due))
    }
}

enum Peer {
    Din(din::Session<Station>),
    Iso(iso2::Session<Station>),
}
struct Server {
    peer: Peer,
    rx: Vec<u8>,
    tx: Vec<u8>,
    arena: Vec<u8>,
    deadline: Option<u64>,
    closed: bool,
}
impl Server {
    fn new(c: Config, plant: Shared) -> Self {
        let policy = Station::new(c, plant);
        let peer = match c.standard {
            Standard::Din => Peer::Din(din::Session::new(policy)),
            Standard::Iso2 => Peer::Iso(iso2::Session::new(policy)),
        };
        Self {
            peer,
            rx: vec![0; BUFFER],
            tx: vec![0; BUFFER],
            arena: vec![0; 65536],
            deadline: None,
            closed: false,
        }
    }
    fn policy(&self) -> &Station {
        match &self.peer {
            Peer::Din(s) => s.secc(),
            Peer::Iso(s) => s.secc(),
        }
    }
    fn state(&self) -> String {
        match &self.peer {
            Peer::Din(s) => format!("{:?}", s.state()),
            Peer::Iso(s) => format!("{:?}", s.state()),
        }
    }
    fn step(&mut self, now: u64, input: Rx) -> Reply {
        let result = match &mut self.peer {
            Peer::Din(s) => s.handle(
                input,
                &mut din::Buffers {
                    rx: &mut self.rx,
                    tx: &mut self.tx,
                    arena: &mut self.arena,
                },
            ),
            Peer::Iso(s) => s.handle(
                input,
                &mut iso2::Buffers {
                    rx: &mut self.rx,
                    tx: &mut self.tx,
                    arena: &mut self.arena,
                },
            ),
        };
        match result.timer {
            Some(StationTimer::Arm { ms, .. }) => self.deadline = Some(now + u64::from(ms)),
            Some(StationTimer::Cancel(_)) => self.deadline = None,
            None => {}
        }
        self.closed |= result.close;
        result
    }
    fn deliver(
        &mut self,
        now: u64,
        packet: &[u8],
        chunk: usize,
        reads: &mut usize,
    ) -> Result<Vec<u8>> {
        let mut sent = 0;
        for part in packet.chunks(chunk) {
            ensure!(
                sent == 0 && !self.closed,
                "SECC replied before end of frame"
            );
            let space = match &mut self.peer {
                Peer::Din(s) => s.rx_space(&mut self.rx),
                Peer::Iso(s) => s.rx_space(&mut self.rx),
            };
            space
                .get_mut(..part.len())
                .context("SECC input capacity")?
                .copy_from_slice(part);
            *reads += 1;
            sent = self.step(now, Rx::Received(part.len())).send;
        }
        ensure!(sent > 0, "SECC had no response in {}", self.state());
        Ok(self.tx[..sent].to_vec())
    }
}

include!("worker.rs");

enum Pending {
    Signal(Event),
    Bytes(Vec<u8>),
}
struct Loop<'a, 't> {
    net: &'a mut super::network::Network,
    config: Config,
    ev: &'a mut dyn Machine,
    station: Worker,
    plant: Shared,
    log: &'a mut Trace<'t>,
    check: Inspector,
    dead: Deadlines,
    sap: bool,
    pending: VecDeque<Pending>,
}
impl Loop<'_, '_> {
    // Sample after the sender created its bytes, before the receiving peer consumes them.
    fn snapshot(&mut self, request: bool) {
        let secc = if self.sap {
            if request {
                "Negotiating".to_string()
            } else if self.config.scenario == Scenario::NoCommon {
                "NoCommonProtocol".to_string()
            } else {
                "ProtocolChosen".to_string()
            }
        } else {
            self.station.state()
        };
        self.log.sent(format!("{:?}", self.ev.state()), secc);
    }
    fn advance(&mut self, now: u64) -> Result<()> {
        ensure!(now >= self.log.now, "virtual clock reversal");
        if let Some((timer, due)) = self.dead.next() {
            ensure!(due >= now, "missed EVCC deadline {timer:?}")
        }
        if let Some(due) = self.station.status.deadline {
            ensure!(due >= now, "missed SECC deadline")
        }
        self.plant.borrow_mut().advance(now);
        self.log.now = now;
        Ok(())
    }
    fn queue(&mut self, ev: Event) {
        self.pending.push_front(Pending::Signal(ev))
    }
    fn signal(&mut self, cp: Reading) -> Result<()> {
        self.plant.borrow_mut().c = cp.state == State::C;
        let measured = match cp.state {
            State::B | State::C => {
                let capture = self.log.sensor.context("no paired observation")?;
                ensure!(capture.acceptance(), "signal out of range");
                capture.describe(cp.state == State::C)
            }
            _ => "disconnected".into(),
        };
        self.log.local("CP", format!("{:?}", cp.state), measured);
        self.log.confirm(true, &[])?;
        self.station.event(self.log.now, Rx::Pilot(cp))?;
        self.queue(Event::Pilot(cp));
        Ok(())
    }
    fn receive(&mut self, data: Vec<u8>) -> Result<evcc_core::session::Step> {
        let mut chunks = data.chunks(self.config.chunk).peekable();
        while let Some(part) = chunks.next() {
            self.ev
                .rx_space()
                .get_mut(..part.len())
                .context("EVCC input capacity")?
                .copy_from_slice(part);
            self.log.reads += 1;
            let step = self.ev.handle(Event::Received(part.len()));
            if chunks.peek().is_none() {
                return Ok(step);
            }
            ensure!(
                step.end.is_none() && step.send.is_none() && step.notice.is_none(),
                "EVCC acted on a partial frame"
            );
            for cmd in step.timers.iter() {
                self.dead.update(self.log.now, cmd)
            }
        }
        bail!("empty application response")
    }
    fn send(&mut self, len: usize) -> Result<()> {
        // The peer may have closed after writing its last answer. In particular the
        // DIN EVCC tries to send a courtesy stop after a negative EIM decision.
        // A closed stream reports EOF locally. No extra request reaches the SECC.
        if self.station.status.closed {
            self.log
                .local("Stream", "PeerClosed", "EOF before next write");
            self.queue(Event::ConnectionClosed);
            return Ok(());
        }
        let packet =
            self.net
                .transfer(self.log.now, true, &self.ev.tx()[..len], self.config.chunk)?;
        self.check
            .observe(self.log, true, self.sap, &packet, &self.plant.borrow())?;
        self.snapshot(true);
        self.log.confirm(true, &packet)?;
        let (outbound, inbound_ms) = self.log.schedule.cost(self.log.station_ms.len());
        self.advance(self.log.now + outbound)?;
        self.log.station_ms.push(self.log.now);
        let answer = if self.sap {
            // A separate length-delimited buffer for the station's negotiation handler.
            let mut inbound = Vec::new();
            for part in packet.chunks(self.config.chunk) {
                inbound.extend_from_slice(part);
                self.log.reads += 1;
            }
            select(self.config, &inbound)?
        } else {
            self.station.exchange(self.log, packet)?
        };
        if self.config.scenario == Scenario::Timeout
            && !self.sap
            && self.station.status.demands == 1
        {
            self.log.local(
                "Stream",
                "LinkStalled",
                "synthetic stream stopped before response delivery",
            );
            return Ok(());
        }
        self.advance(self.log.now + inbound_ms)?;
        let answer = self
            .net
            .transfer(self.log.now, false, &answer, self.config.chunk)?;
        self.check
            .observe(self.log, false, self.sap, &answer, &self.plant.borrow())?;
        self.snapshot(false);
        self.log.confirm(false, &answer)?;
        if self.sap {
            self.sap = false;
            if self.config.scenario != Scenario::NoCommon {
                self.station
                    .event(self.log.now, Rx::Connected { secured: false })?;
                self.station
                    .event(self.log.now, Rx::Pilot(Reading::CONNECTED))?;
            }
        }
        self.pending.push_back(Pending::Bytes(answer));
        Ok(())
    }
    fn record(&mut self) {
        let p = self.plant.borrow();
        self.log.samples.push(Sample {
            ms: self.log.now,
            millivolts: (p.inlet_v * 1000.).round() as i64,
            milliamps: (p.current_a * 1000.).round() as i64,
            soc_percent: p.soc(),
            energy_mwh: p.energy_mwh(),
        });
    }
    fn on_notice(&mut self, n: Notice) -> Result<()> {
        match n {
            Notice::ControlPilot(cp) => {
                if cp == ControlPilot::C {
                    self.log
                        .local("Plant", "LockRequested", "waiting for virtual connector");
                    if self.config.scenario == Scenario::LockTimeout {
                        // Stay in B. Do not acknowledge a physical action that did not complete.
                        return Ok(());
                    }
                    self.advance(self.log.now + self.config.scenario.settling_ms().0)?;
                    self.plant.borrow_mut().locked = true;
                    self.log.local("Plant", "Locked", "virtual confirmation");
                }
                let level = match cp {
                    ControlPilot::B => Reading::CONNECTED,
                    ControlPilot::C => Reading::CHARGING,
                };
                self.signal(level)?;
            }
            Notice::CloseContactors => {
                ensure!(self.plant.borrow().ready(), "premature virtual closure");
                self.log
                    .local("Plant", "ClosureRequested", "awaiting virtual feedback");
                if self.config.scenario == Scenario::ContactorTimeout {
                    return Ok(());
                }
                self.advance(self.log.now + self.config.scenario.settling_ms().1)?;
                self.plant.borrow_mut().close();
                self.log.local("Plant", "ContactorsClosed", "simulated");
                self.queue(Event::ContactorsClosed);
            }
            Notice::ChargeLoop(status) => {
                let read = self.plant.borrow().current_a;
                let max = status.maximum_charge_current.to_f64();
                ensure!(
                    max.is_finite() && max > 0.0 && read <= max,
                    "invalid limit or actual current above received limit"
                );
                self.plant.borrow_mut().received_limit_a = Some(max);
                ensure!(
                    (read - status.present_current.to_f64()).abs() < 0.01,
                    "virtual meter and decoded status differ"
                );
                self.record();
                if self.config.scenario == Scenario::Unplug {
                    self.plant.borrow_mut().open();
                    self.signal(Reading {
                        state: State::A,
                        pwm: Pwm::Off,
                    })?;
                } else if self.config.scenario.until_target() {
                    if self.plant.borrow().soc() >= self.config.scenario.goal() {
                        self.log.local(
                            "Plant",
                            "TargetReached",
                            if self.config.scenario == Scenario::Demo {
                                "98% / pyPLC demo tick"
                            } else {
                                "80% / integrated energy"
                            },
                        );
                        self.queue(Event::StopRequested)
                    }
                } else if self.log.samples.len() >= usize::from(self.config.cycles) {
                    ensure!(
                        self.config.scenario != Scenario::StationStop,
                        "station stop was not recognized"
                    );
                    self.log
                        .local("Plant", "LocalStop", "EVCC requested a normal stop");
                    self.queue(Event::StopRequested);
                }
            }
            Notice::StopEnergyTransfer { .. } => {
                if self.config.scenario == Scenario::StationStop {
                    self.record()
                }
                self.plant.borrow_mut().current_a = 0.;
                self.log.local("Plant", "CurrentZero", "simulated");
                self.queue(Event::EnergyTransferStopped);
            }
            Notice::OpenContactors => {
                ensure!(
                    !self.plant.borrow().enabled,
                    "opening before virtual PowerDelivery stop"
                );
                self.plant.borrow_mut().open();
                self.log.local("Plant", "ContactorsOpened", "simulated");
                self.queue(Event::ContactorsOpened);
            }
            Notice::SessionSetUp { .. } => {
                self.log
                    .local("Policy", "SessionAssigned", "id bound to run")
            }
            Notice::Authorized => self
                .log
                .local("Policy", "Authorized", "synthetic EIM decision"),
            Notice::CableChecked => {
                self.log
                    .local("Policy", "CableChecked", "synthetic insulation result")
            }
            Notice::EnergyTransferStarted => {
                self.log.local("Plant", "DeliveryStarted", "simulated")
            }
            _ => {}
        }
        Ok(())
    }
    fn finish(&mut self, why: EndReason) -> Result<End> {
        let how = self.station.status.ended;
        let outcome = match why {
            EndReason::Completed => {
                ensure!(
                    self.station.state() == "Stopped"
                        && matches!(how, Some(Ended::Stopped(Stop::Terminate))),
                    "SECC did not terminate: {how:?}"
                );
                ensure!(self.check.closed(), "protocol conversation incomplete");
                ensure!(
                    self.plant.borrow().off() && !self.plant.borrow().c,
                    "output was not off at SessionStop"
                );
                Outcome::Completed
            }
            EndReason::RejectedDin(din::ResponseCode::Failed)
            | EndReason::RejectedIso2(iso2::ResponseCode::Failed) => {
                let reason = self
                    .log
                    .rows
                    .iter()
                    .rev()
                    .find(|r| r.layer == "V2G" && r.info.starts_with("Failed"))
                    .context("missing negative response")?;
                match reason.name.as_str() {
                    "AuthorizationRes" | "ContractAuthenticationRes" => {
                        Outcome::AuthorizationDenied
                    }
                    "CableCheckRes" => Outcome::CableCheckFailed,
                    name => bail!("unexpected rejection in {name}"),
                }
            }
            EndReason::Timeout => Outcome::TimedOut,
            EndReason::NoCommonProtocol => Outcome::NoProtocol,
            EndReason::Emergency(_) | EndReason::PilotFault(_) => {
                ensure!(
                    matches!(how, Some(Ended::Emergency(_) | Ended::PilotFault(_))),
                    "SECC did not detect pilot loss"
                );
                Outcome::PilotLost
            }
            other => bail!("unhandled EVCC end: {other:?}"),
        };
        let evcc = format!("{why:?}");
        let secc = match how {
            Some(how) => format!("{how:?}"),
            None if outcome == Outcome::NoProtocol => "NoNegotiation".into(),
            None => format!("{} / virtual transport closed", self.station.state()),
        };
        if outcome != Outcome::Completed {
            self.plant.borrow_mut().open();
            self.log.local(
                "Bench",
                "FailClosed",
                "virtual outputs cleared by supervisor",
            );
        }
        if self.plant.borrow().locked {
            ensure!(self.plant.borrow().off(), "unlock before outputs are off");
            self.plant.borrow_mut().locked = false;
            self.log.local("Plant", "Unlocked", "virtual release");
        }
        self.log
            .local("Stream", "Closed", format!("{evcc} / {secc}"));
        Ok(End {
            outcome,
            evcc,
            secc,
            off: self.plant.borrow().off() && !self.plant.borrow().locked,
            total_mwh: self.plant.borrow().energy_mwh(),
        })
    }
    fn drive(&mut self) -> Result<End> {
        self.queue(Event::Start { secured: false });
        self.queue(Event::Pilot(Reading::CONNECTED));
        // A 40% to 80% run at 18 kW needs about 30,200 negotiated DC requests.
        let max_loops = if self.config.scenario == Scenario::Full {
            40_000
        } else if self.config.scenario.until_target() {
            2_000
        } else {
            usize::from(self.config.cycles)
        };
        for _ in 0..(2000 + 10 * max_loops) {
            let step = match self.pending.pop_front() {
                Some(Pending::Signal(e)) => self.ev.handle(e),
                Some(Pending::Bytes(data)) => self.receive(data)?,
                None => {
                    let (timer, due) = self.dead.take().ok_or_else(|| {
                        anyhow!(
                            "no progress at {:?} / {}",
                            self.ev.state(),
                            self.station.state()
                        )
                    })?;
                    self.advance(due)?;
                    if timer != Timer::Poll {
                        self.log
                            .local("Timer", format!("{timer:?}"), "EVCC deadline");
                    }
                    self.ev.handle(Event::TimerExpired(timer))
                }
            };
            for cmd in step.timers.iter() {
                self.dead.update(self.log.now, cmd)
            }
            // Both outputs belong to the same EVCC step. Publish the notice before
            // sending the next request, which advances the virtual clock.
            if let Some(n) = step.notice {
                self.on_notice(n)?
            }
            if let Some(n) = step.send {
                self.send(n)?
            }
            if let Some(reason) = self.plant.borrow().violation {
                bail!("plant invariant: {reason}")
            }
            if let Some(why) = step.end {
                return self.finish(why);
            }
        }
        bail!("event budget exceeded")
    }
}
pub(super) fn exchange(
    log: &mut Trace,
    config: Config,
    net: &mut super::network::Network,
) -> Result<End> {
    let plant = Shared::new(Plant::new(config));
    plant.borrow_mut().advance(log.now);
    let car = Car(plant.clone());
    let (mut rx, mut tx, mut arena) = (vec![0; BUFFER], vec![0; BUFFER], vec![0; 65536]);
    let mem = Buffers {
        rx: &mut rx,
        tx: &mut tx,
        arena: &mut arena,
    };
    let mut ev: Box<dyn Machine + '_> = match config.standard {
        Standard::Din => Box::new(evcc_core::din::Session::new(
            evcc_core::din::Config {
                precharge_tolerance_v: super::hardware::SETTLED_DELTA_V,
                ..evcc_core::din::Config::DIN
            },
            car,
            NoLog,
            mem,
        )),
        Standard::Iso2 => Box::new(evcc_core::iso2::Session::new(
            evcc_core::iso2::Config {
                precharge_tolerance_v: super::hardware::SETTLED_DELTA_V,
                ..evcc_core::iso2::Config::ISO2_DC
            },
            car,
            NoLog,
            mem,
        )),
    };
    let mut task = Loop {
        net,
        config,
        ev: ev.as_mut(),
        station: Worker::new(config, plant.clone())?,
        plant,
        log,
        check: Inspector::new(config.standard),
        dead: Deadlines::default(),
        sap: true,
        pending: VecDeque::new(),
    };
    task.drive()
}
