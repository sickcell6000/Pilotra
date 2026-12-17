//! Discrete, non-electrical hardware model. It has no device drivers or power outputs.
mod clocked;
use super::{
    policy::{Phase, Polls, DEMO_TICK_MS},
    Config, Scenario,
};
pub(super) use clocked::Wave;
use evcc_core::{
    ev::{DcConnector, DcEv, DcLimits, DcPlugEv, Ev, ScheduleRequest},
    Rational as R,
};
use evse_core::{
    common::{Ended, Progress},
    din, iso2,
};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

// Both simulated workers must wait for the fixed virtual plant to settle.
// This internal tolerance is not a hardware limit or an interoperability claim.
pub(super) const SETTLED_DELTA_V: u16 = 1;
const V_LIMIT: f64 = 450.;
const P_LIMIT: f64 = 24000.;
const CAPACITY_WH: u64 = 40_000;
const NJ_PER_WH: u64 = 3_600_000_000_000;

#[derive(Default)]
pub(super) struct Plant {
    worker: Option<clocked::Clocked>,
    frozen_half: Option<u8>,
    pub locked: bool,
    pack_v: f64,
    car_a: f64,
    pub scenario: Scenario,
    /// Set exclusively by the EVCC after it decodes a charge-loop response.
    pub received_limit_a: Option<f64>,
    demo_since: Option<u64>,
    demo_final: Option<u8>,
    precharge_stalled: bool,
    initial_wh: u64,
    pub now: u64,
    pub c: bool,
    pub contactors: bool,
    pub enabled: bool,
    pub inlet_v: f64,
    pub current_a: f64,
    energy_nj: u64,
    pub isolation_ok: bool,
    pub authorized: bool,
    pub violation: Option<&'static str>,
    pub precharge_since: Option<u64>,
}
#[derive(Clone)]
pub(super) struct Shared(Arc<RwLock<Plant>>);
impl Shared {
    pub(super) fn new(plant: Plant) -> Self {
        Self(Arc::new(RwLock::new(plant)))
    }
    pub(super) fn borrow(&self) -> RwLockReadGuard<'_, Plant> {
        self.0.read().expect("virtual plant guard")
    }
    pub(super) fn borrow_mut(&self) -> RwLockWriteGuard<'_, Plant> {
        self.0.write().expect("virtual plant guard")
    }
}

impl Plant {
    pub fn new(config: Config) -> Self {
        let model = config.equipment;
        Self {
            scenario: config.scenario,
            pack_v: model.pack_v.into(),
            car_a: model.vehicle_a.into(),
            precharge_stalled: config.scenario == Scenario::PrechargeTimeout,
            initial_wh: model.initial_wh.into(),
            ..Self::default()
        }
    }
    pub fn advance(&mut self, t: u64) {
        assert!(t >= self.now);
        // mV * mA * ms = nJ. The fixed-point integral preserves half-mWh ties and
        // avoids a floating-point drift of SOC boundaries in very long sessions.
        if self.enabled && self.contactors {
            let mv = (self.inlet_v * 1000.).round() as u64;
            let ma = (self.current_a * 1000.).round() as u64;
            self.energy_nj += mv * ma * (t - self.now);
        }
        self.tick_worker(t - self.now);
        self.now = t;
    }
    pub fn close(&mut self) {
        self.contactors = true;
        if self.scenario == Scenario::Demo && self.worker.is_none() {
            self.demo_since = Some(self.now);
        }
    }
    pub fn soc(&self) -> u8 {
        if self.worker.is_some() {
            return self.half_pct() / 2;
        }
        if self.scenario == Scenario::Demo {
            if let Some(last) = self.demo_final {
                return last;
            }
            let elapsed = self.demo_since.map_or(0, |start| self.now - start);
            return (20 + elapsed / (2 * DEMO_TICK_MS)).min(100) as u8;
        }
        let total = self.initial_wh * NJ_PER_WH + self.energy_nj;
        (total / (CAPACITY_WH * NJ_PER_WH / 100)).min(100) as u8
    }
    pub fn energy_mwh(&self) -> i64 {
        const UNIT: u64 = NJ_PER_WH / 1000;
        ((self.energy_nj + UNIT / 2) / UNIT) as i64
    }
    pub fn open(&mut self) {
        self.freeze_worker();
        if self.scenario == Scenario::Demo && self.contactors {
            self.demo_final = Some(self.soc());
        }
        self.contactors = false;
        self.enabled = false;
        self.current_a = 0.;
        self.inlet_v = 0.;
        self.precharge_since = None;
    }
    pub fn off(&self) -> bool {
        !self.contactors && !self.enabled && self.inlet_v == 0. && self.current_a == 0.
    }
    pub fn ready(&self) -> bool {
        self.locked
            && self.authorized
            && self.c
            && self.isolation_ok
            && (self.inlet_v - self.pack_v).abs() < f64::from(SETTLED_DELTA_V)
    }
    fn delivery(&mut self, start: bool) -> bool {
        if start && !(self.ready() && self.contactors) {
            self.violation = Some("not ready for virtual delivery");
            return false;
        }
        self.enabled = start;
        if !start {
            self.current_a = 0.;
        }
        true
    }
    // Linear bench approximation: ramp between polls, capped at the virtual pack voltage.
    fn ramp(&mut self, target: f64) -> f64 {
        if !(self.locked && self.c && self.authorized && self.isolation_ok && !self.contactors) {
            self.violation = Some("unexpected precharge");
            return 0.;
        }
        let started = *self.precharge_since.get_or_insert(self.now);
        if let Some(w) = &mut self.worker {
            w.last_inlet = w.read_v();
            if !w.sample_precharge(target, self.pack_v) {
                self.violation = Some("precharge setpoint disagrees with simulated pack");
            }
            return self.indicated_v();
        }
        let ceiling = if self.precharge_stalled {
            self.pack_v / 2.
        } else {
            self.pack_v
        };
        let elapsed = self.now - started;
        let ramp_v = if self.scenario == Scenario::Ramp {
            (elapsed / 200 * 60) as f64
        } else {
            elapsed as f64
        };
        self.inlet_v = target.min(ceiling).min(ramp_v);
        self.inlet_v
    }
}

#[derive(Clone)]
pub(super) struct Car(pub Shared);
impl Ev for Car {
    fn evcc_id(&self) -> &str {
        "LAB-VEHICLE"
    }
    fn evcc_mac(&self) -> [u8; 6] {
        super::link::CAR
    }
    fn now_micros(&self) -> u64 {
        self.0.borrow().now * 1000
    }
    fn present_soc(&self) -> Option<u8> {
        Some(self.0.borrow().soc())
    }
    fn schedule_request(&self) -> ScheduleRequest {
        let p = self.0.borrow();
        let target = p.scenario.goal();
        ScheduleRequest {
            departure_time: 3600,
            minimum_soc: None,
            target_soc: Some(target),
            target_energy: R::from_f64(
                (CAPACITY_WH * u64::from(target) / 100 - p.initial_wh) as f64,
            ),
            maximum_energy: R::from_f64(CAPACITY_WH as f64),
            minimum_energy: R::ZERO,
        }
    }
}
impl DcEv for Car {
    fn dc_limits(&self) -> DcLimits {
        let p = self.0.borrow();
        let demo = p.scenario == Scenario::Demo;
        DcLimits {
            maximum_charge_power: R::from_f64(20000.),
            minimum_charge_power: R::from_f64(200.),
            maximum_charge_current: R::from_f64(p.car_a),
            minimum_charge_current: R::from_f64(1.),
            maximum_voltage: R::from_f64(if p.worker.is_some() {
                270.
            } else if demo {
                230.
            } else {
                410.
            }),
            minimum_voltage: R::from_f64(if demo { 200. } else { 240. }),
            target_soc: Some(p.scenario.goal()),
        }
    }
    fn dc_loop_limits(&self) -> DcLimits {
        let mut limits = self.dc_limits();
        let p = self.0.borrow();
        // A stepped request near the target tests changes in demand without
        // pretending to model chemistry, temperature or an actual BMS.
        let battery_limit = match (p.scenario, p.energy_mwh()) {
            (Scenario::Taper, 38_000..) => 5.,
            (Scenario::Taper, 32_000..) => 10.,
            (Scenario::Taper, 20_000..) => 25.,
            _ => p.car_a,
        };
        limits.maximum_charge_current =
            R::from_f64(battery_limit.min(p.received_limit_a.unwrap_or(p.car_a)));
        limits
    }
    fn battery_voltage(&self) -> R {
        R::from_f64(self.0.borrow().pack_v)
    }
    fn inlet_voltage(&self) -> R {
        let p = self.0.borrow();
        R::from_f64(
            p.worker
                .as_ref()
                .map_or(p.inlet_v, |sample| sample.last_inlet),
        )
    }
}
impl DcPlugEv for Car {
    fn dc_connector(&self) -> DcConnector {
        DcConnector::Extended
    }
}

pub(super) struct Station {
    config: Config,
    plant: Shared,
    auth: Polls,
    parameters: Polls,
    cable: Polls,
    welds: u16,
    pub demands: u16,
    pub ended: Option<Ended>,
}
impl Station {
    pub fn new(config: Config, plant: Shared) -> Self {
        Self {
            config,
            plant,
            auth: Polls::default(),
            parameters: Polls::default(),
            cable: Polls::default(),
            welds: 0,
            demands: 0,
            ended: None,
        }
    }
    fn ready_for(&mut self, phase: Phase) -> bool {
        let mut p = self.plant.borrow_mut();
        let now = p.now;
        if let Some(worker) = &mut p.worker {
            return worker.progress(phase, now);
        }
        let poll = match phase {
            Phase::Authentication => &mut self.auth,
            Phase::Parameters => &mut self.parameters,
            Phase::Cable => &mut self.cable,
        };
        poll.ready(self.config.scenario, phase, now)
    }
    fn authorization<T>(&mut self, ok: T, denied: T) -> Progress<T> {
        if !self.ready_for(Phase::Authentication) {
            return Progress::Ongoing;
        }
        if self.config.scenario == Scenario::Denied {
            return Progress::Done(denied);
        }
        self.plant.borrow_mut().authorized = true;
        Progress::Done(ok)
    }
    fn check<T>(&mut self, ok: T, denied: T) -> Progress<T> {
        if !self.ready_for(Phase::Cable) {
            return Progress::Ongoing;
        }
        if self.config.scenario == Scenario::CableRejected {
            return Progress::Done(denied);
        }
        let mut p = self.plant.borrow_mut();
        p.isolation_ok = p.locked && p.c && p.authorized && !p.contactors;
        if !p.isolation_ok {
            p.violation = Some("cable check out of sequence")
        }
        Progress::Done(ok)
    }
    fn offer_ready(&mut self) -> bool {
        self.ready_for(Phase::Parameters)
    }
    fn residual_v(&mut self) -> f64 {
        self.welds += 1;
        let mut p = self.plant.borrow_mut();
        if !p.off() {
            p.violation = Some("residual measurement before virtual disconnection");
        }
        if let Some(worker) = &mut p.worker {
            return worker.first_weld();
        }
        // Separate residual observer. No change to delivered energy or inlet voltage.
        match (self.config.scenario, self.welds) {
            (Scenario::Feedback, 1) => 100.,
            (Scenario::Feedback, 2) => 70.,
            _ => 0.,
        }
    }
    fn offered_a(&self) -> f64 {
        match (self.config.scenario, self.demands) {
            (Scenario::Derating, 3..=5) => 12.,
            _ => self.max_current(),
        }
    }
    fn max_current(&self) -> f64 {
        self.config.equipment.station_a.into()
    }
    fn supply(&mut self, target_v: f64, target_a: f64) -> (f64, f64, bool) {
        let mut p = self.plant.borrow_mut();
        self.demands += 1;
        if !(p.enabled
            && p.ready()
            && p.contactors
            && (p.pack_v..=V_LIMIT).contains(&target_v)
            && (0.0..=self.max_current()).contains(&target_a)
            && target_v * target_a <= P_LIMIT)
        {
            p.violation = Some("current requested without a valid virtual circuit");
            return (0., 0., true);
        }
        if let Some(worker) = &mut p.worker {
            let shutdown = worker.loop_sample(target_a, self.demands);
            return (p.indicated_v(), p.current_a, shutdown);
        }
        // The simplified load holds pack voltage. Current has a finite rise and obeys the offer.
        p.current_a = target_a
            .min(self.offered_a())
            .min(P_LIMIT / p.pack_v)
            .min(p.current_a + 15.);
        (
            p.inlet_v,
            p.current_a,
            self.config.scenario == Scenario::StationStop && self.demands >= self.config.cycles,
        )
    }
}

impl din::DinSecc for Station {
    fn authorize(&mut self) -> Progress<din::ResponseCode> {
        self.authorization(din::ResponseCode::Ok, din::ResponseCode::Failed)
    }
    fn charge_parameters(
        &mut self,
        _: &din70121::types::DcEvChargeParameter,
    ) -> Progress<(din::ResponseCode, din::Offer)> {
        use din70121::types::{
            DcEvseChargeParameter, DcEvseStatus, DcEvseStatusCode, EvseNotification,
            PhysicalValue as V, UnitSymbol,
            UnitSymbol::{A, W},
        };
        if !self.offer_ready() {
            return Progress::Ongoing;
        }
        let parameter = DcEvseChargeParameter {
            dc_evse_status: DcEvseStatus {
                evse_isolation_status: None,
                evse_status_code: DcEvseStatusCode::EvseReady,
                notification_max_delay: 0,
                evse_notification: EvseNotification::None,
            },
            evse_maximum_current_limit: V::from_f64(self.max_current(), A),
            evse_maximum_power_limit: Some(V::from_f64(P_LIMIT, W)),
            evse_maximum_voltage_limit: V::from_f64(V_LIMIT, UnitSymbol::V),
            evse_minimum_current_limit: V::from_f64(1., A),
            evse_minimum_voltage_limit: V::from_f64(200., UnitSymbol::V),
            evse_current_regulation_tolerance: None,
            evse_peak_current_ripple: V::from_f64(0., A),
            evse_energy_to_be_delivered: None,
        };
        Progress::Done((
            din::ResponseCode::Ok,
            din::Offer {
                parameter,
                p_max_w: P_LIMIT as i16,
            },
        ))
    }
    fn cable_check(&mut self) -> Progress<din::ResponseCode> {
        self.check(din::ResponseCode::Ok, din::ResponseCode::Failed)
    }
    fn pre_charge(
        &mut self,
        target: din70121::types::PhysicalValue,
    ) -> din70121::types::PhysicalValue {
        din70121::types::PhysicalValue::from_f64(
            self.plant.borrow_mut().ramp(target.to_f64()),
            din70121::types::UnitSymbol::V,
        )
    }
    fn power_delivery(&mut self, req: &din70121::body::PowerDeliveryReq<'_>) -> din::ResponseCode {
        if self.plant.borrow_mut().delivery(req.ready_to_charge_state) {
            din::ResponseCode::Ok
        } else {
            din::ResponseCode::Failed
        }
    }
    fn welding_detection(&mut self) -> (din::ResponseCode, din70121::types::PhysicalValue) {
        (
            din::ResponseCode::Ok,
            din70121::types::PhysicalValue::from_f64(
                self.residual_v(),
                din70121::types::UnitSymbol::V,
            ),
        )
    }
    fn current_demand(
        &mut self,
        req: &din70121::body::CurrentDemandReq,
        _: &din70121::types::DcEvChargeParameter,
    ) -> din::LoopAnswer {
        use din70121::types::{PhysicalValue, UnitSymbol};
        let (v, a, shutdown) = self.supply(
            req.ev_target_voltage.to_f64(),
            req.ev_target_current.to_f64(),
        );
        din::LoopAnswer {
            response_code: din::ResponseCode::Ok,
            shutdown,
            present_voltage: PhysicalValue::from_f64(v, UnitSymbol::V),
            present_current: PhysicalValue::from_f64(a, UnitSymbol::A),
            current_limit_achieved: a >= self.offered_a(),
            voltage_limit_achieved: false,
            power_limit_achieved: false,
            maximum_voltage: None,
            maximum_current: Some(PhysicalValue::from_f64(self.offered_a(), UnitSymbol::A)),
            maximum_power: None,
        }
    }
    fn session_ended(&mut self, how: Ended) {
        self.ended = Some(how);
    }
}

impl iso2::Iso2Secc for Station {
    fn authorize(
        &mut self,
        _: &iso15118_2::header::MessageHeader<'_>,
        _: &iso15118_2::body::AuthorizationReq<'_>,
    ) -> Progress<iso2::ResponseCode> {
        self.authorization(iso2::ResponseCode::Ok, iso2::ResponseCode::Failed)
    }
    fn charge_parameters(
        &mut self,
        _: &iso15118_2::body::ChargeParameterDiscoveryReq,
        _: bool,
    ) -> Progress<(iso2::ResponseCode, iso2::Offer)> {
        use iso15118_2::{
            body::EvseChargeParameterChoice,
            types::{
                DcEvseChargeParameter, DcEvseStatus, DcEvseStatusCode, EvseNotification,
                PhysicalValue as V, UnitSymbol,
                UnitSymbol::{A, W},
            },
        };
        if !self.offer_ready() {
            return Progress::Ongoing;
        }
        let parameter = EvseChargeParameterChoice::Dc(DcEvseChargeParameter {
            dc_evse_status: DcEvseStatus {
                evse_isolation_status: None,
                evse_status_code: DcEvseStatusCode::EvseReady,
                notification_max_delay: 0,
                evse_notification: EvseNotification::None,
            },
            evse_maximum_current_limit: V::from_f64(self.max_current(), A),
            evse_maximum_power_limit: V::from_f64(P_LIMIT, W),
            evse_maximum_voltage_limit: V::from_f64(V_LIMIT, UnitSymbol::V),
            evse_minimum_current_limit: V::from_f64(1., A),
            evse_minimum_voltage_limit: V::from_f64(200., UnitSymbol::V),
            evse_current_regulation_tolerance: None,
            evse_peak_current_ripple: V::from_f64(0., A),
            evse_energy_to_be_delivered: None,
        });
        Progress::Done((
            iso2::ResponseCode::Ok,
            iso2::Offer {
                parameter,
                p_max: V::from_f64(P_LIMIT, W),
            },
        ))
    }
    fn power_delivery(
        &mut self,
        req: &iso15118_2::body::PowerDeliveryReq<'_>,
    ) -> iso2::ResponseCode {
        use iso15118_2::types::ChargeProgress;
        if self
            .plant
            .borrow_mut()
            .delivery(req.charge_progress == ChargeProgress::Start)
        {
            iso2::ResponseCode::Ok
        } else {
            iso2::ResponseCode::Failed
        }
    }
    fn session_ended(&mut self, how: Ended) {
        self.ended = Some(how);
    }
}
impl iso2::Iso2DcSecc for Station {
    fn cable_check(&mut self) -> Progress<iso2::ResponseCode> {
        self.check(iso2::ResponseCode::Ok, iso2::ResponseCode::Failed)
    }
    fn pre_charge(
        &mut self,
        target: iso15118_2::types::PhysicalValue,
    ) -> iso15118_2::types::PhysicalValue {
        iso15118_2::types::PhysicalValue::from_f64(
            self.plant.borrow_mut().ramp(target.to_f64()),
            iso15118_2::types::UnitSymbol::V,
        )
    }
    fn welding_detection(&mut self) -> (iso2::ResponseCode, iso15118_2::types::PhysicalValue) {
        (
            iso2::ResponseCode::Ok,
            iso15118_2::types::PhysicalValue::from_f64(
                self.residual_v(),
                iso15118_2::types::UnitSymbol::V,
            ),
        )
    }
    fn dc_loop(
        &mut self,
        req: &iso15118_2::body::CurrentDemandReq,
        _: Option<iso15118_2::types::PhysicalValue>,
    ) -> iso2::DcLoopAnswer {
        use iso15118_2::types::{EvseNotification, PhysicalValue, UnitSymbol};
        let (v, a, shutdown) = self.supply(
            req.ev_target_voltage.to_f64(),
            req.ev_target_current.to_f64(),
        );
        iso2::DcLoopAnswer {
            response_code: iso2::ResponseCode::Ok,
            shutdown,
            notification: EvseNotification::None,
            present_voltage: PhysicalValue::from_f64(v, UnitSymbol::V),
            present_current: PhysicalValue::from_f64(a, UnitSymbol::A),
            current_limit_achieved: a >= self.offered_a(),
            voltage_limit_achieved: false,
            power_limit_achieved: false,
            maximum_voltage: None,
            maximum_current: Some(PhysicalValue::from_f64(self.offered_a(), UnitSymbol::A)),
            maximum_power: None,
            meter_info: None,
            receipt_required: None,
        }
    }
}
