//! Closed, deterministic simulator. No socket, device handle, external frame or identity input.
//! All "hardware" variables refer to synthetic values shared only by the virtual plant.
mod audit;
pub mod boot;
mod cadence;
pub mod connection;
pub use cadence::{scheduled_pair, Schedule};
mod evidence;
pub mod fixtures;
mod hardware;
mod ledger;
mod link;
#[cfg(test)]
mod normal_tests;
pub use evidence::pilot_profiles;
pub use ledger::{ChargePlan, ChargeReply, ChargeRequest, Ledger};
mod messages;
pub mod negotiation;
mod network;
mod policy;
#[cfg(all(test, pilot_reference))]
mod reference;
pub mod report;
mod session;
pub use session::compat::{
    compatible_pairs, paired_observations, reading_study, timing_matrix, MatchedRun,
};
#[cfg(test)]
mod tests;
pub mod upstream;

use anyhow::{ensure, Result};
use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Standard {
    Din,
    Iso2,
}
impl Standard {
    pub const ALL: [Self; 2] = [Self::Din, Self::Iso2];
    pub fn slug(self) -> &'static str {
        match self {
            Self::Din => "din",
            Self::Iso2 => "iso2",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Din => "DIN 70121",
            Self::Iso2 => "ISO 15118-2",
        }
    }
    fn protocol(self) -> iso15118::Protocol {
        match self {
            Self::Din => iso15118::Protocol::Din70121,
            Self::Iso2 => iso15118::Protocol::Iso2,
        }
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Scenario {
    #[default]
    Normal,
    Demo,
    Immediate,
    Patient,
    AuthTimeout,
    ParameterTimeout,
    CableTimeout,
    Feedback,
    Taper,
    Derating,
    Ramp,
    Custom,
    TargetSoc,
    Full,
    LockTimeout,
    CableRejected,
    PrechargeTimeout,
    ContactorTimeout,
    Limited,
    SdpRetry,
    NoCommon,
    Denied,
    Timeout,
    Unplug,
    HeavyCp,
    StationStop,
    NoLink,
}
impl Scenario {
    pub const QUICK: [Self; 26] = [
        Self::Demo,
        Self::Immediate,
        Self::Patient,
        Self::AuthTimeout,
        Self::ParameterTimeout,
        Self::CableTimeout,
        Self::Feedback,
        Self::Taper,
        Self::Derating,
        Self::Ramp,
        Self::Normal,
        Self::Custom,
        Self::StationStop,
        Self::Limited,
        Self::TargetSoc,
        Self::SdpRetry,
        Self::NoCommon,
        Self::Denied,
        Self::LockTimeout,
        Self::CableRejected,
        Self::PrechargeTimeout,
        Self::ContactorTimeout,
        Self::Timeout,
        Self::Unplug,
        Self::HeavyCp,
        Self::NoLink,
    ];
    pub fn all() -> impl Iterator<Item = Self> {
        Self::QUICK.into_iter().chain([Self::Full])
    }
    pub fn until_target(self) -> bool {
        matches!(
            self,
            Self::Full | Self::TargetSoc | Self::Taper | Self::Demo
        )
    }
    pub fn uses_cycles(self) -> bool {
        matches!(
            self,
            Self::Normal
                | Self::StationStop
                | Self::SdpRetry
                | Self::Limited
                | Self::Custom
                | Self::Immediate
                | Self::Patient
                | Self::Feedback
                | Self::Derating
                | Self::Ramp
        )
    }
    pub fn slug(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Demo => "pyplc-demo",
            Self::Immediate => "ready-now",
            Self::Patient => "wait-ready",
            Self::AuthTimeout => "auth-timeout",
            Self::ParameterTimeout => "offer-timeout",
            Self::CableTimeout => "cable-timeout",
            Self::Feedback => "feedback",
            Self::Taper => "taper",
            Self::Derating => "derating",
            Self::Ramp => "slow-precharge",
            Self::Custom => "custom",
            Self::Full => "full",
            Self::TargetSoc => "target-soc",
            Self::LockTimeout => "lock-timeout",
            Self::CableRejected => "cable-rejected",
            Self::PrechargeTimeout => "precharge-timeout",
            Self::ContactorTimeout => "contactor-timeout",
            Self::Limited => "limited",
            Self::SdpRetry => "sdp-retry",
            Self::NoCommon => "no-common",
            Self::Denied => "denied",
            Self::Timeout => "timeout",
            Self::Unplug => "unplug",
            Self::HeavyCp => "cp-load",
            Self::StationStop => "station-stop",
            Self::NoLink => "no-link",
        }
    }
}
/// Fixed pack model. These values never leave the offline simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Equipment {
    pub pack_v: u16,
    pub vehicle_a: u16,
    pub station_a: u16,
    pub initial_wh: u32,
}
impl Equipment {
    pub fn preset(scenario: Scenario) -> Self {
        if scenario == Scenario::Demo {
            return Self {
                pack_v: 230,
                vehicle_a: 10,
                station_a: 60,
                initial_wh: 8_000,
            };
        }
        if scenario == Scenario::Custom {
            return Self {
                pack_v: 330,
                vehicle_a: 35,
                station_a: 30,
                initial_wh: 10_000,
            };
        }
        Self {
            pack_v: 360,
            vehicle_a: 50,
            station_a: if scenario == Scenario::Limited {
                24
            } else {
                60
            },
            initial_wh: if scenario == Scenario::Taper {
                31_960
            } else if scenario == Scenario::TargetSoc {
                31_990
            } else {
                16_000
            },
        }
    }
    pub fn soc_pct(&self) -> f64 {
        f64::from(self.initial_wh) / 400.
    }
    fn check(self, scenario: Scenario) -> Result<()> {
        if scenario != Scenario::Custom {
            ensure!(
                self == Self::preset(scenario),
                "equipment overrides require --scenario custom"
            );
        } else {
            ensure!(
                (300..=390).contains(&self.pack_v),
                "pack-v must be 300..390"
            );
            ensure!(
                (5..=50).contains(&self.vehicle_a),
                "vehicle-a must be 5..50"
            );
            ensure!(
                (5..=60).contains(&self.station_a),
                "station-a must be 5..60"
            );
            ensure!(
                (2000..=30000).contains(&self.initial_wh) && self.initial_wh.is_multiple_of(400),
                "start-soc must be 5..75 percent"
            );
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Config {
    pub standard: Standard,
    pub scenario: Scenario,
    pub equipment: Equipment,
    /// Number of current-loop responses before a requested stop on round-based runs.
    pub cycles: u16,
    /// Upper bound on bytes per in-memory stream read. No wall-clock sleeps.
    pub chunk: usize,
}
impl Config {
    pub fn new(standard: Standard) -> Self {
        Self::for_case(standard, Scenario::Normal)
    }
    pub fn for_case(standard: Standard, scenario: Scenario) -> Self {
        Self {
            standard,
            scenario,
            equipment: Equipment::preset(scenario),
            cycles: 8,
            chunk: 7,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Outcome {
    Completed,
    NoProtocol,
    AuthorizationDenied,
    CableCheckFailed,
    TimedOut,
    PilotLost,
    PilotOutOfRange,
    NoLink,
}
impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Controllers {
    pub evcc: String,
    pub secc: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub ms: u64,
    pub layer: &'static str,
    pub from: &'static str,
    pub to: &'static str,
    pub name: String,
    pub bytes: usize,
    pub info: String,
    /// Index into Run::states. Only application messages have a send-time snapshot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<usize>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Sample {
    pub ms: u64,
    pub millivolts: i64,
    pub milliamps: i64,
    pub soc_percent: u8,
    pub energy_mwh: i64,
}
#[derive(Debug, Serialize)]
pub struct Run {
    pub schedule: Schedule,
    pub station_ms: Vec<u64>,
    pub ledger: Ledger,
    pub circuit: &'static str,
    pub config: Config,
    pub outcome: Outcome,
    pub elapsed_ms: u64,
    pub rows: Vec<Row>,
    pub states: Vec<Controllers>,
    pub samples: Vec<Sample>,
    pub evcc_end: String,
    pub secc_end: String,
    pub v2g_frames: usize,
    pub stream_reads: usize,
    pub independent_decodes: usize,
    /// Includes simulated delivery during a transport stall, even if the car received no sample.
    pub total_mwh: i64,
    pub power_off: bool,
    pub pilot_final: &'static str,
}

/// A paired host can only confirm a locally generated event. There is no
/// callback for injecting documents, addresses, clocks, charger data or profiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    pub from_ev: bool,
    pub layer: &'static str,
    pub name: String,
    pub at_ms: u64,
    pub length: usize,
    pub fingerprint: [u8; 32],
}
pub type Observer<'a> = dyn FnMut(&Checkpoint) -> std::result::Result<(), String> + 'a;

#[derive(Default)]
struct Trace<'a> {
    schedule: Schedule,
    station_ms: Vec<u64>,
    ledger: Ledger,
    sensor: Option<evidence::State>,
    observer: Option<&'a mut Observer<'a>>,
    now: u64,
    rows: Vec<Row>,
    states: Vec<Controllers>,
    samples: Vec<Sample>,
    reads: usize,
    checks: usize,
    frames: usize,
}
impl Trace<'_> {
    fn confirm(&mut self, local_from_ev: bool, document: &[u8]) -> Result<()> {
        use sha2::{Digest, Sha256};
        let Some(check) = self.observer.as_mut() else {
            return Ok(());
        };
        let row = self.rows.last().expect("event");
        let mut sha = Sha256::new();
        sha.update(b"Pilot B1 laboratory checkpoint/1");
        sha.update(serde_json::to_vec(row)?);
        if let Some(k) = row.state {
            sha.update(serde_json::to_vec(&self.states[k])?)
        }
        if matches!(row.layer, "SAP" | "V2G") {
            ensure!(document.len() == row.bytes, "incomplete local document");
            sha.update(document);
        } else {
            ensure!(document.is_empty(), "metadata only for link events");
        }
        check(&Checkpoint {
            from_ev: match row.from {
                "EVCC" => true,
                "SECC" => false,
                _ => local_from_ev,
            },
            layer: row.layer,
            name: row.name.clone(),
            at_ms: row.ms,
            length: row.bytes,
            fingerprint: sha.finalize().into(),
        })
        .map_err(anyhow::Error::msg)
    }
    fn row(
        &mut self,
        layer: &'static str,
        from: &'static str,
        to: &'static str,
        name: impl Into<String>,
        bytes: usize,
        info: impl Into<String>,
    ) {
        self.rows.push(Row {
            ms: self.now,
            layer,
            from,
            to,
            name: name.into(),
            bytes,
            info: info.into(),
            state: None,
        });
    }
    fn sent(&mut self, evcc: String, secc: String) {
        let state = self
            .states
            .iter()
            .position(|s| s.evcc == evcc && s.secc == secc)
            .unwrap_or_else(|| {
                self.states.push(Controllers { evcc, secc });
                self.states.len() - 1
            });
        self.rows
            .last_mut()
            .expect("a snapshot follows an application row")
            .state = Some(state);
    }
    fn local(&mut self, layer: &'static str, name: impl Into<String>, info: impl Into<String>) {
        self.row(layer, "Bench", "Bench", name, 0, info)
    }
}
struct End {
    outcome: Outcome,
    evcc: String,
    secc: String,
    off: bool,
    total_mwh: i64,
}
impl End {
    fn early(outcome: Outcome) -> Self {
        Self {
            outcome,
            evcc: String::from("NotStarted"),
            secc: String::from("NotStarted"),
            off: true,
            total_mwh: 0,
        }
    }
}

impl Config {
    pub fn validate(self) -> Result<()> {
        self.equipment.check(self.scenario)?;
        ensure!((1..=2000).contains(&self.cycles), "cycles must be 1..2000");
        ensure!((1..=16384).contains(&self.chunk), "chunk must be 1..16384");
        Ok(())
    }
}
pub fn simulate(config: Config) -> Result<Run> {
    checked_simulation(config, None, None, Schedule::Regular)
}
pub fn paired(config: Config, observer: &mut Observer<'_>) -> Result<Run> {
    checked_simulation(config, Some(observer), None, Schedule::Regular)
}
/// Select only a precompiled low-voltage checkpoint set. No external messages.
pub fn fixture_pair(standard: Standard, index: usize) -> Result<Run> {
    checked_simulation(
        Config::new(standard),
        None,
        Some(evidence::parse(index)?),
        Schedule::Regular,
    )
}
fn checked_simulation<'a>(
    config: Config,
    observer: Option<&'a mut Observer<'a>>,
    fixture: Option<evidence::State>,
    schedule: Schedule,
) -> Result<Run> {
    config.validate()?;
    let mut trace = Trace {
        schedule,
        observer,
        sensor: Some(match fixture {
            Some(s) => s,
            None => evidence::reference(config.scenario == Scenario::HeavyCp)?,
        }),
        ..Trace::default()
    };
    let end = if let Some(end) = link::connect(&mut trace, config)? {
        end
    } else {
        let mut net = network::Network::new()?;
        link::discover(&mut trace, &mut net, config.scenario == Scenario::SdpRetry)?;
        let end = session::exchange(&mut trace, config, &mut net)?;
        net.close(
            &mut trace,
            !matches!(end.outcome, Outcome::TimedOut | Outcome::PilotLost),
        )?;
        end
    };
    ensure!(end.off, "virtual plant still enabled");
    trace.local(
        "Bench",
        "PowerOff",
        "virtual output disabled, contactors open",
    );
    trace.now += 20;
    trace.local("CP", "A", "disconnected");
    trace.confirm(true, &[])?;
    let result = Run {
        schedule,
        station_ms: trace.station_ms,
        ledger: trace.ledger,
        circuit: trace.sensor.expect("sensor initialized").code,
        config,
        outcome: end.outcome,
        elapsed_ms: trace.now,
        rows: trace.rows,
        states: trace.states,
        samples: trace.samples,
        evcc_end: end.evcc,
        secc_end: end.secc,
        v2g_frames: trace.frames,
        stream_reads: trace.reads,
        independent_decodes: trace.checks,
        total_mwh: end.total_mwh,
        power_off: end.off,
        pilot_final: "A",
    };
    audit::verify(&result)?;
    Ok(result)
}
