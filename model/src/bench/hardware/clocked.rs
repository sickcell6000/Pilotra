//! Only used for the fixed pyPLC comparison runs. The original bench policy
//! remains the control. All values here are synthetic samples, not I/O.
use super::super::upstream::Example;
use super::{Phase, Plant, DEMO_TICK_MS};

/// Closed, deterministic substitutes for the upstream random() source.
/// A/B studies are always entirely synthetic. This is not ADC code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::bench) enum Wave {
    Zero,
    Quarter,
    Half,
    Upper,
    Cycle,
}
impl Wave {
    fn next(self, tick: u64) -> f64 {
        let q = match self {
            Self::Zero => 0,
            Self::Quarter => 64,
            Self::Half => 128,
            Self::Upper => 255,
            Self::Cycle => (77 * tick + 19) % 256,
        };
        q as f64 / 256.
    }
}
pub(super) struct Clocked {
    wave: Wave,
    tick: u64,
    in_loop: bool,
    weld: bool,
    measurement: f64,
    pub(super) example: Example,
    offered: [u16; 3],
    check_at: Option<u64>,
    ramping: bool,
    sample_next: Option<f64>,
    pub(super) last_inlet: f64,
    target_dv: Option<u16>,
}

impl Clocked {
    pub(super) fn new(example: Example, wave: Wave) -> Self {
        Self {
            wave,
            tick: 0,
            in_loop: false,
            weld: false,
            measurement: 0.,
            example,
            offered: [0; 3],
            check_at: None,
            ramping: false,
            sample_next: None,
            last_inlet: 0.,
            target_dv: None,
        }
    }
    pub(super) fn progress(&mut self, phase: Phase, now: u64) -> bool {
        use Example::*;
        use Phase::*;
        let slot = &mut self.offered[phase as usize];
        *slot += 1;
        let call = *slot;
        match (phase, self.example) {
            (Authentication, WaitForUserExpired)
            | (Parameters, WaitForParamsExpired)
            | (Cable, WaitForCableExpired) => false,
            (Authentication, LastReady) => call == 120,
            (Parameters, LastReady) => call == 60,
            (Cable, LastReady) => call == 61,
            (Authentication, WaitForReady) => call == 4,
            (Parameters, WaitForReady) => call == 3,
            (Cable, WaitForReady) => call == 5,
            (Authentication, _) => call >= 2,
            (Parameters, _) => true,
            (Cable, _) => now - *self.check_at.get_or_insert(now) >= 49 * DEMO_TICK_MS,
        }
    }
    pub(super) fn sample_precharge(&mut self, target: f64, pack: f64) -> bool {
        self.ramping = (target - pack).abs() < 1e-7;
        self.target_dv = self.ramping.then_some((target * 10.).round() as u16);
        self.ramping
    }
    pub(super) fn loop_sample(&mut self, target: f64, n: u16) -> bool {
        self.ramping = false;
        let shutdown = self.example == Example::StationStop && n == 8;
        self.sample_next = Some(if shutdown { 0. } else { target });
        shutdown
    }
    pub(super) fn read_v(&self) -> f64 {
        (self.measurement * 10.).trunc() / 10.
    }
    pub(super) fn first_weld(&mut self) -> f64 {
        // The reading on entry still belongs to the preceding worker tick.
        self.weld = true;
        self.read_v()
    }
    pub(super) fn disable(&mut self) {
        self.sample_next = None;
        self.ramping = false;
    }
}
impl Plant {
    pub(in crate::bench) fn model_worker(&mut self, example: Example, wave: Wave) {
        self.worker = Some(Clocked::new(example, wave));
    }
    /// pyPlcWorker calls hardware before dispatching a new application event.
    /// Only whole 30 ms virtual ticks occur in the compatibility suite.
    pub(super) fn tick_worker(&mut self, delta: u64) {
        let Some(s) = &mut self.worker else { return };
        assert!(delta.is_multiple_of(DEMO_TICK_MS));
        if delta == 0 {
            return;
        }
        assert_eq!(delta, DEMO_TICK_MS);
        s.tick += 1;
        if let Some(next) = s.sample_next.take() {
            s.in_loop = true;
            self.current_a = if self.enabled && self.contactors {
                next
            } else {
                0.
            };
        }
        if s.ramping && s.example != Example::WaitForInletExpired {
            for _ in 0..delta / DEMO_TICK_MS {
                self.inlet_v = self.inlet_v.max(self.pack_v * 0.5);
                if self.inlet_v < self.pack_v - 30. {
                    self.inlet_v += 2.;
                }
                if self.inlet_v < self.pack_v {
                    self.inlet_v += 0.5;
                }
            }
        }
        // Only the observation is perturbed. The underlying plateau, the
        // energy integral and the independent readiness test are unchanged.
        let noise = s.wave.next(s.tick);
        s.measurement = if s.weld {
            s.measurement * 0.95 + 3. * noise
        } else if s.in_loop {
            self.pack_v + 3. * noise
        } else if s.ramping && s.example != Example::WaitForInletExpired {
            self.inlet_v
        } else {
            2. * noise
        };
    }
    pub(in crate::bench) fn indicated_v(&self) -> f64 {
        self.worker.as_ref().map_or(self.inlet_v, Clocked::read_v)
    }
    pub(in crate::bench) fn half_pct(&self) -> u8 {
        assert!(self.worker.is_some());
        self.frozen_half.unwrap_or_else(|| {
            (40 + self.demo_since.map_or(0, |t| (self.now - t) / DEMO_TICK_MS)).min(200) as u8
        })
    }
    pub(in crate::bench) fn observed_precharge_request(&self) -> Option<u16> {
        self.worker.as_ref()?.target_dv
    }
    pub(in crate::bench) fn begin_feedback_wait(&mut self) {
        // The accelerated battery advances during the feedback wait. The
        // simulated contactors remain open until an independent confirmation.
        assert!(self.worker.is_some() && self.demo_since.is_none() && !self.contactors);
        self.demo_since = Some(self.now);
    }
    pub(in crate::bench) fn clear_output(&mut self) {
        assert!(self.worker.is_some());
        self.enabled = false;
        self.current_a = 0.;
        self.worker.as_mut().unwrap().disable();
    }
    pub(super) fn freeze_worker(&mut self) {
        let half = self.worker.as_ref().map(|_| self.half_pct());
        if let Some(worker) = &mut self.worker {
            self.frozen_half = half;
            worker.last_inlet = self.inlet_v;
            worker.disable();
        }
    }
}
