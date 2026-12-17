//! Synthetic, single-pair channel. All messages and all modem state live only in this run.
//! There are no NICs, routable endpoints, live modem settings or packet export APIs.
use super::{session::Deadlines, Config, End, Outcome, Scenario, Trace};
use anyhow::{anyhow, bail, ensure, Context, Result};
use control_pilot::Reading;
use evcc_core::{sdp, slac as vehicle, Timer};
use evse_core::slac as station;
use homeplug::{mmtype as kind, Frame};
use std::collections::VecDeque;
use v2gtp::sdp::{Request, Response, Security, Transport};

pub(super) const CAR: [u8; 6] = [2, 0, 0, 0, 0, 1];
pub(super) const POST: [u8; 6] = [2, 0, 0, 0, 0, 2];

/// Repeatable synthetic entropy for a private in-memory test, never for a modem.
struct Fixture(u8);
impl station::Random for Fixture {
    fn nmk(&mut self) -> [u8; 16] {
        self.0 = self.0.wrapping_add(1);
        [self.0; 16]
    }
}

enum Input {
    ToCar(Vec<u8>),
    ToPost(Vec<u8>),
    Joined,
    Start,
    CarPilot,
    PostPilot,
}
struct Pair {
    ev: vehicle::Machine,
    post: station::Machine<Fixture>,
    car_dead: Deadlines,
    post_dead: Vec<(station::Timer, u64)>,
    queue: VecDeque<Input>,
    joined: bool,
    ready: bool,
    match_ok: bool,
    failed: bool,
}
fn label(frame: &[u8]) -> Result<&'static str> {
    let f = Frame::parse(frame).context("missing virtual SLAC frame")?;
    ensure!(
        f.message().is_some(),
        "synthetic SLAC frame failed decoding"
    );
    Ok(match f.mmtype {
        kind::SLAC_PARM_REQ => "CM_SLAC_PARM.REQ",
        kind::SLAC_PARM_CNF => "CM_SLAC_PARM.CNF",
        kind::START_ATTEN_CHAR_IND => "CM_START_ATTEN_CHAR.IND",
        kind::MNBC_SOUND_IND => "CM_MNBC_SOUND.IND",
        kind::ATTEN_CHAR_IND => "CM_ATTEN_CHAR.IND",
        kind::ATTEN_CHAR_RSP => "CM_ATTEN_CHAR.RSP",
        kind::SLAC_MATCH_REQ => "CM_SLAC_MATCH.REQ",
        kind::SLAC_MATCH_CNF => "CM_SLAC_MATCH.CNF",
        _ => bail!("unexpected frame for a single direct pair"),
    })
}
impl Pair {
    fn new() -> Self {
        let settings = station::Config {
            attenuation: Some(5),
            ..station::Config::DEFAULT
        };
        Self {
            ev: vehicle::Machine::new(vehicle::Config::DEFAULT),
            post: station::Machine::new(settings, POST, Fixture(0)),
            car_dead: Deadlines::default(),
            post_dead: Vec::new(),
            queue: VecDeque::from([Input::PostPilot, Input::CarPilot, Input::Start]),
            joined: false,
            ready: false,
            match_ok: false,
            failed: false,
        }
    }
    fn pump(&mut self, t: &mut Trace, available: bool) -> Result<bool> {
        let mut tx = [0u8; 512];
        let mut link_at = None;
        let mut post_set = None;
        let mut car_set = None;
        for _ in 0..4096 {
            if self.ready && self.match_ok && self.joined {
                return Ok(true);
            }
            if self.failed {
                return Ok(false);
            }
            let event = self.queue.pop_front();
            let (post, car) = match event {
                Some(Input::CarPilot) => (
                    None,
                    Some(
                        self.ev
                            .handle(vehicle::Event::Pilot(Reading::CONNECTED), &mut tx),
                    ),
                ),
                Some(Input::PostPilot) => (
                    Some(
                        self.post
                            .handle(station::Event::Pilot(Reading::CONNECTED), &mut tx),
                    ),
                    None,
                ),
                Some(Input::Start) => (
                    None,
                    Some(self.ev.handle(
                        vehicle::Event::Start {
                            mac: CAR,
                            run_id: *b"LAB-DC01",
                        },
                        &mut tx,
                    )),
                ),
                Some(Input::ToCar(data)) => (
                    None,
                    Some(self.ev.handle(vehicle::Event::Frame(&data), &mut tx)),
                ),
                Some(Input::ToPost(data)) => (
                    Some(self.post.handle(station::Event::Frame(&data), &mut tx)),
                    None,
                ),
                Some(Input::Joined) => {
                    (None, Some(self.ev.handle(vehicle::Event::LinkUp, &mut tx)))
                }
                None => {
                    let ev_time = self.car_dead.next().map_or(u64::MAX, |x| x.1);
                    let post_time = self.post_dead.iter().map(|x| x.1).min().unwrap_or(u64::MAX);
                    let next = ev_time.min(post_time).min(link_at.unwrap_or(u64::MAX));
                    ensure!(
                        next != u64::MAX && next >= t.now,
                        "no progress in virtual matching"
                    );
                    t.now = next;
                    if link_at == Some(next) {
                        link_at = None;
                        self.joined = true;
                        self.queue.push_back(Input::Joined);
                        (
                            Some(self.post.handle(station::Event::LinkUp, &mut tx)),
                            None,
                        )
                    } else if next == ev_time {
                        let (timer, _) = self.car_dead.take().context("missing EVCC timer")?;
                        (
                            None,
                            Some(self.ev.handle(vehicle::Event::TimerExpired(timer), &mut tx)),
                        )
                    } else {
                        let i = self
                            .post_dead
                            .iter()
                            .position(|x| x.1 == next)
                            .context("missing SECC timer")?;
                        let timer = self.post_dead.remove(i).0;
                        (
                            Some(
                                self.post
                                    .handle(station::Event::TimerExpired(timer), &mut tx),
                            ),
                            None,
                        )
                    }
                }
            };
            if let Some(p) = post {
                self.post_dead
                    .retain(|(timer, _)| !p.timers.clear.applies(*timer));
                for cmd in p.timers.iter() {
                    let timer = match cmd {
                        station::TimerCmd::Cancel(k) | station::TimerCmd::Arm { timer: k, .. } => k,
                    };
                    self.post_dead.retain(|(k, _)| *k != timer);
                    if let station::TimerCmd::Arm { ms, .. } = cmd {
                        self.post_dead.push((timer, t.now + u64::from(ms)));
                    }
                }
                if let Some(n) = p.send {
                    t.row("SLAC", "SECC", "EVCC", label(&tx[..n])?, n, "");
                    t.confirm(false, &[])?;
                    self.queue.push_back(Input::ToCar(tx[..n].to_vec()));
                }
                if let Some(pair) = p.set_key {
                    post_set = Some(pair)
                }
                if let Some(out) = p.notice {
                    match out {
                        station::Notice::LinkReady(yes) => self.ready = yes,
                        station::Notice::Failed { .. } | station::Notice::NoSlac => {
                            self.failed = true
                        }
                    }
                }
            }
            if let Some(c) = car {
                for cmd in c.timers.iter() {
                    self.car_dead.update(t.now, cmd)
                }
                if let Some(n) = c.send {
                    t.row(
                        "SLAC",
                        "EVCC",
                        "SECC",
                        label(&tx[..n])?,
                        n,
                        if available { "" } else { "no channel" },
                    );
                    t.confirm(true, &[])?;
                    if available {
                        self.queue.push_back(Input::ToPost(tx[..n].to_vec()))
                    }
                }
                if let Some(pair) = c.set_key {
                    car_set = Some(pair)
                }
                if let Some(out) = c.outcome {
                    self.match_ok = matches!(out, vehicle::Outcome::Matched { evse: POST, .. });
                    self.failed = !self.match_ok;
                }
            }
            if !self.joined && link_at.is_none() && post_set.is_some() && post_set == car_set {
                link_at = Some(t.now + 50);
            }
        }
        bail!("SLAC event budget exhausted")
    }
}

pub(super) fn discover(
    t: &mut Trace,
    net: &mut super::network::Network,
    retry: bool,
) -> Result<()> {
    let mut client = sdp::Client::new(sdp::Config::new(Security::NoTls));
    let mut request = [0; 128];
    let mut answer = [0; 128];
    let mut event = sdp::Event::Start;
    for attempt in 0..2 {
        let start = client
            .handle(event, &mut request)
            .map_err(|_| anyhow!("SDP request buffer"))?;
        let n = start.send.context("SDP did not produce a request")?;
        let request_data = net.request(t.now, &request[..n])?;
        let v2gtp::Parse::Frame(packet) =
            v2gtp::parse(&request_data, 128).map_err(|e| anyhow!("{e:?}"))?
        else {
            bail!("incomplete SDP request")
        };
        ensure!(
            packet.payload_type == v2gtp::PayloadType::SDP_REQUEST && packet.consumed == n,
            "bad SDP type"
        );
        let decoded = Request::from_payload(packet.payload).map_err(|e| anyhow!("{e:?}"))?;
        ensure!(
            decoded.transport == Transport::Tcp && decoded.security == Security::NoTls,
            "unsupported SDP options"
        );
        t.row(
            "SDP",
            "EVCC",
            "SECC",
            "SECCDiscoveryReq",
            n,
            "EIM / TCP (virtual)",
        );
        t.confirm(true, &[])?;
        if attempt == 0 && retry {
            let mut timers = Deadlines::default();
            for cmd in start.timers.iter() {
                timers.update(t.now, cmd)
            }
            let (timer, due) = timers.take().context("no SDP retry timer")?;
            ensure!(timer == Timer::Sdp, "wrong timer");
            t.now = due;
            t.local(
                "Timer",
                "SdpRetry",
                "first request intentionally unanswered",
            );
            event = sdp::Event::TimerExpired;
            continue;
        }
        let (address, port) = net.endpoint();
        let endpoint = Response {
            address,
            port,
            security: decoded.security,
            transport: decoded.transport,
        };
        let used = endpoint
            .to_datagram(&mut answer)
            .map_err(|_| anyhow!("SDP response buffer"))?;
        t.now += 4;
        t.row(
            "SDP",
            "SECC",
            "EVCC",
            "SECCDiscoveryRes",
            used,
            "synthetic endpoint",
        );
        t.confirm(false, &[])?;
        let delivered = net.response(t.now, &answer[..used])?;
        let result = client
            .handle(sdp::Event::Datagram(&delivered), &mut request)
            .map_err(|_| anyhow!("SDP receive buffer"))?;
        ensure!(
            matches!(result.outcome,Some(sdp::Outcome::Found(e)) if e==endpoint),
            "SDP disagreed"
        );
        if let Some(sdp::Outcome::Found(e)) = result.outcome {
            t.now += 6;
            return net.open(t, e.address, e.port);
        }
    }
    bail!("discovery did not complete")
}

pub(super) fn connect(t: &mut Trace, c: Config) -> Result<Option<End>> {
    t.local("CP", "A", "DC idle");
    t.now += 20;
    let cp = t.sensor.context("no pilot observations")?;
    if !cp.acceptance() {
        t.local(
            "CP",
            "Invalid",
            format!("{} · paired fixture outside the acceptance window", cp.code),
        );
        return Ok(Some(End::early(Outcome::PilotOutOfRange)));
    }
    t.local("CP", "B", cp.describe(false));
    t.confirm(true, &[])?;
    let ok = Pair::new().pump(t, c.scenario != Scenario::NoLink)?;
    if !ok {
        t.local("SLAC", "NoLink", "timeout in virtual matching");
        return Ok(Some(End::early(Outcome::NoLink)));
    }
    t.local(
        "SLAC",
        "LinkReady",
        "direct model, synthetic attenuation, no RF",
    );
    t.confirm(false, &[])?;
    Ok(None)
}
