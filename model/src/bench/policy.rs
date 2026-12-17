//! Normal lab behaviours. Only elapsed *virtual* time changes a pending result.
//! No wall-clock timers, external messages, device controls or real battery data.
use super::Scenario;

#[derive(Clone, Copy)]
pub(super) enum Phase {
    Authentication,
    Parameters,
    Cable,
}

#[derive(Default)]
pub(super) struct Polls {
    first: Option<u64>,
}

impl Polls {
    /// Both schemas use the same EIM policy. One station per session owns the
    /// three independent clocks. A late poll must never reset a phase's clock.
    pub fn ready(&mut self, mode: Scenario, phase: Phase, now: u64) -> bool {
        let elapsed = now - *self.first.get_or_insert(now);
        let wait = match (mode, phase) {
            (Scenario::AuthTimeout, Phase::Authentication)
            | (Scenario::ParameterTimeout, Phase::Parameters)
            | (Scenario::CableTimeout, Phase::Cable) => return false,
            (Scenario::Immediate, _) => 0,
            (Scenario::Patient, Phase::Authentication) => 1_000,
            (Scenario::Patient, Phase::Parameters) => 600,
            (Scenario::Patient, Phase::Cable) => 2_000,
            (Scenario::Demo, Phase::Cable) => 49 * DEMO_TICK_MS,
            (_, Phase::Parameters) => 0,
            (_, Phase::Authentication | Phase::Cable) => 1,
        };
        elapsed >= wait
    }
}

/// The source demo increments by half a percent per work cycle. Select a
/// deterministic 30 ms tick from fsmPev.isTooLong. Count complete ticks
/// since virtual closure. This artificial SOC is separate from the Wh ledger.
pub(super) const DEMO_TICK_MS: u64 = 30;

impl Scenario {
    pub fn goal(self) -> u8 {
        if self == Self::Demo {
            98
        } else {
            80
        }
    }

    pub(super) fn settling_ms(self) -> (u64, u64) {
        match self {
            Self::Feedback => (450, 330),
            Self::Demo => (30, 330),
            _ => (20, 0),
        }
    }
}
