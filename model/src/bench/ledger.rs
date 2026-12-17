//! Structured observations from the *decoded* application messages of this pair.
//! Only physical quantities and progress are retained. No raw frames or identities.
use super::{hardware::Plant, Run, Scenario};
use anyhow::{ensure, Context, Result};
use serde::Serialize;

#[derive(Debug, PartialEq, Clone, Copy, Serialize)]
pub struct ChargePlan {
    pub initial_soc: u8,
    pub full_soc: u8,
    pub target_soc: u8,
    pub capacity_wh: u32,
    pub request_wh: u32,
    pub vehicle_max_ma: i64,
    pub vehicle_max_mv: i64,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ChargeRequest {
    pub ms: u64,
    pub soc: u8,
    pub target_ma: i64,
    pub target_mv: i64,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ChargeReply {
    pub ms: u64,
    pub present_ma: i64,
    pub present_mv: i64,
    pub limit_ma: i64,
    pub limiting: bool,
}
#[derive(Default, Debug, Serialize)]
pub struct Ledger {
    service: Option<u16>,
    pub external_payment: bool,
    pub plan: Option<ChargePlan>,
    pub station_max_ma: Option<i64>,
    pub requests: Vec<ChargeRequest>,
    pub replies: Vec<ChargeReply>,
    pub residual_mv: Vec<i64>,
}

fn milli(value: f64) -> i64 {
    (value * 1000.).round() as i64
}

// DIN allows the unit to be absent. Both local transmitters are required to
// include their units, even when the encoding makes a unit optional.
macro_rules! decoded {
    ($v:expr, $unit:ident) => {{
        let value = $v;
        ensure!(
            Option::<UnitSymbol>::from(value.unit) == Some(UnitSymbol::$unit),
            "missing or inconsistent physical unit"
        );
        value.to_f64()
    }};
}

fn verify_soc(received: i8, meter: &Plant) -> Result<()> {
    ensure!(
        received == meter.soc() as i8,
        "inconsistent SOC at request time"
    );
    Ok(())
}

macro_rules! quantities {
    ($fn:ident, $pkg:ident, $body:path, $select:ident) => {
        pub(super) fn $fn(&mut self, body: $body, meter: &Plant) -> Result<()> {
            use $body as B;
            use $pkg::{
                body::{
                    EvChargeParameterChoice, EvPowerDeliveryParameterChoice,
                    EvseChargeParameterChoice,
                },
                types::{EvseProcessing, PaymentOption, UnitSymbol},
            };
            let ms = meter.now;
            match body {
                B::ServiceDiscoveryRes(v) => {
                    let (id, external) = service!($pkg, v);
                    ensure!(external, "local service did not offer EIM");
                    self.service = Some(id);
                }
                B::$select(v) => {
                    let items = v.selected_service_list.selected_service;
                    ensure!(
                        items.len() == 1
                            && Some(items[0].service_id) == self.service
                            && v.selected_payment_option == PaymentOption::ExternalPayment,
                        "selected payment or service does not match the offer"
                    );
                    self.external_payment = true;
                }
                B::ChargeParameterDiscoveryReq(v) => {
                    let EvChargeParameterChoice::Dc(p) = v.ev_charge_parameter else {
                        anyhow::bail!("expected DC parameters")
                    };
                    verify_soc(p.dc_ev_status.evresssoc, meter)?;
                    let plan = ChargePlan {
                        initial_soc: p.dc_ev_status.evresssoc.try_into()?,
                        full_soc: p.full_soc.context("full SOC")?.try_into()?,
                        target_soc: p.bulk_soc.context("SOC goal")?.try_into()?,
                        capacity_wh: decoded!(p.ev_energy_capacity.context("capacity")?, Wh) as u32,
                        request_wh: decoded!(p.ev_energy_request.context("requested energy")?, Wh)
                            as u32,
                        vehicle_max_ma: milli(decoded!(p.ev_maximum_current_limit, A)),
                        vehicle_max_mv: milli(decoded!(p.ev_maximum_voltage_limit, V)),
                    };
                    ensure!(
                        self.plan.is_none_or(|previous| previous == plan),
                        "charge request changed across polls"
                    );
                    self.plan = Some(plan);
                }
                B::ChargeParameterDiscoveryRes(v)
                    if v.evse_processing == EvseProcessing::Finished =>
                {
                    let EvseChargeParameterChoice::Dc(p) = v.evse_charge_parameter else {
                        anyhow::bail!("missing station DC offer")
                    };
                    self.station_max_ma = Some(milli(decoded!(p.evse_maximum_current_limit, A)));
                }
                B::CableCheckReq(v) => verify_soc(v.dc_ev_status.evresssoc, meter)?,
                B::PreChargeReq(v) => {
                    verify_soc(v.dc_ev_status.evresssoc, meter)?;
                    ensure!(
                        decoded!(v.ev_target_voltage, V) > 0.0
                            && decoded!(v.ev_target_current, A) > 0.0,
                        "invalid precharge targets"
                    );
                }
                B::PowerDeliveryReq(v) => {
                    let EvPowerDeliveryParameterChoice::Dc(p) =
                        v.ev_power_delivery_parameter.context("DC delivery")?;
                    verify_soc(p.dc_ev_status.evresssoc, meter)?;
                    ensure!(
                        p.charging_complete != p.dc_ev_status.ev_ready,
                        "delivery request flags disagree"
                    );
                }
                B::CurrentDemandReq(v) => {
                    verify_soc(v.dc_ev_status.evresssoc, meter)?;
                    self.requests.push(ChargeRequest {
                        ms,
                        soc: v.dc_ev_status.evresssoc.try_into()?,
                        target_ma: milli(decoded!(v.ev_target_current, A)),
                        target_mv: milli(decoded!(v.ev_target_voltage, V)),
                    });
                }
                B::CurrentDemandRes(v) => {
                    self.replies.push(ChargeReply {
                        ms,
                        present_ma: milli(decoded!(v.evse_present_current, A)),
                        present_mv: milli(decoded!(v.evse_present_voltage, V)),
                        limit_ma: milli(decoded!(
                            v.evse_maximum_current_limit.context("latest limit")?,
                            A
                        )),
                        limiting: v.evse_current_limit_achieved,
                    });
                }
                B::WeldingDetectionReq(v) => verify_soc(v.dc_ev_status.evresssoc, meter)?,
                B::WeldingDetectionRes(v) => self
                    .residual_mv
                    .push(milli(decoded!(v.evse_present_voltage, V))),
                _ => {}
            }
            Ok(())
        }
    };
}

macro_rules! service {
    (din70121,$v:expr) => {
        (
            $v.charge_service.service_tag.service_id,
            $v.payment_options
                .payment_option
                .contains(&PaymentOption::ExternalPayment),
        )
    };
    (iso15118_2,$v:expr) => {
        (
            $v.charge_service.service_id,
            $v.payment_option_list
                .payment_option
                .contains(&PaymentOption::ExternalPayment),
        )
    };
}

impl Ledger {
    quantities!(
        din,
        din70121,
        din70121::def::BodyElementChoice,
        ServicePaymentSelectionReq
    );
    quantities!(
        iso,
        iso15118_2,
        iso15118_2::body::BodyElementChoice,
        PaymentServiceSelectionReq
    );
}

/// Rebuild the energy solely from received quantities and event times. The plant
/// integrates in u64 at every clock advance. This oracle uses i128 on the two
/// portions of each interval split at the observed SECC decision time.
pub(super) fn reconcile(r: &Run) -> Result<()> {
    let l = &r.ledger;
    let mode = r.config.scenario;
    let equipment = r.config.equipment;
    let seen = |name: &str| r.rows.iter().any(|row| row.name == name);
    ensure!(
        l.external_payment
            == (seen("PaymentServiceSelectionReq") || seen("ServicePaymentSelectionReq"))
            && l.plan.is_some() == seen("ChargeParameterDiscoveryReq")
            && l.station_max_ma.is_some()
                == r.rows
                    .iter()
                    .any(|row| row.name == "ChargeParameterDiscoveryRes"
                        && row.info.ends_with("Finished")),
        "incomplete service or charge plan"
    );
    if let Some(plan) = l.plan {
        ensure!(
            l.external_payment
                && plan.capacity_wh == 40_000
                && plan.full_soc == 100
                && plan.target_soc == mode.goal()
                && u32::from(plan.initial_soc) == equipment.initial_wh / 400
                && plan.request_wh == 400 * u32::from(plan.target_soc) - equipment.initial_wh
                && plan.vehicle_max_ma == 1000 * i64::from(equipment.vehicle_a)
                && plan.vehicle_max_mv
                    == if mode == Scenario::Demo {
                        230_000
                    } else {
                        410_000
                    },
            "published DC parameters do not match the virtual battery"
        );
    }
    if let Some(max) = l.station_max_ma {
        ensure!(
            max == i64::from(equipment.station_a) * 1000,
            "wrong station offer"
        );
    }
    ensure!(
        l.requests.len() == l.replies.len() + usize::from(mode == Scenario::Timeout)
            && l.replies.len() == r.samples.len(),
        "missing decoded current demand data"
    );
    let expected_residual: &[i64] = match (r.outcome, mode) {
        (super::Outcome::Completed, Scenario::Feedback) => &[100_000, 70_000, 0],
        (super::Outcome::Completed, _) => &[0],
        _ => &[],
    };
    ensure!(
        l.residual_mv == expected_residual,
        "unexpected end-of-session measurements"
    );
    if l.replies.is_empty() {
        return Ok(());
    }
    let closed = r
        .rows
        .iter()
        .find(|x| x.name == "ContactorsClosed")
        .context("missing closure")?
        .ms;
    let mut t = closed;
    let mut nj = 0_i128;
    let mut last_ma = 0;
    let mut previous_limit = l.station_max_ma.context("no accepted DC offer")?;
    let vehicle = l.plan.context("no received charge plan")?;
    let mv = i64::from(equipment.pack_v) * 1000;
    let read_mwh = |q: i128| ((q + 1_800_000_000) / 3_600_000_000) as i64;
    let read_soc = |ms: u64, q: i128| -> u8 {
        if mode == Scenario::Demo {
            (20 + (ms - closed) / 60).min(100) as u8
        } else {
            ((i128::from(equipment.initial_wh) * 3_600_000_000_000 + q) / 1_440_000_000_000_000)
                as u8
        }
    };
    let mut decisions = r
        .rows
        .iter()
        .filter(|x| matches!(x.layer, "SAP" | "V2G") && x.from == "EVCC")
        .zip(&r.station_ms)
        .filter_map(|(x, t)| (x.name == "CurrentDemandReq").then_some(*t));
    for (i, ((a, b), m)) in l
        .requests
        .iter()
        .zip(&l.replies)
        .zip(&r.samples)
        .enumerate()
    {
        let applied = decisions.next().context("missing decision time")?;
        ensure!(
            a.ms >= t && a.ms < applied && applied < b.ms && b.ms == m.ms,
            "current-loop times differ"
        );
        let previous_microwatts = i128::from(last_ma * mv);
        let req_nj = nj + previous_microwatts * i128::from(a.ms - t);
        let vehicle_limit = if mode == Scenario::Taper {
            match read_mwh(req_nj) {
                0..=19_999 => 50_000,
                20_000..=31_999 => 25_000,
                32_000..=37_999 => 10_000,
                _ => 5_000,
            }
        } else {
            vehicle.vehicle_max_ma
        };
        let offered = if mode == Scenario::Derating && (2..=4).contains(&i) {
            12_000
        } else {
            1000 * i64::from(equipment.station_a)
        };
        ensure!(
            a.soc == read_soc(a.ms, req_nj)
                && a.target_ma == previous_limit.min(vehicle_limit)
                && a.target_mv == (mv + 5000).min(vehicle.vehicle_max_mv),
            "request disagrees with SOC or the previous limit at round {}",
            i + 1
        );
        ensure!(
            b.limit_ma == offered
                && b.present_ma == a.target_ma.min(last_ma + 15_000).min(offered)
                && b.limiting == (b.present_ma == offered)
                && b.present_mv == mv
                && (b.present_mv, b.present_ma) == (m.millivolts, m.milliamps),
            "station reply differs from the DC envelope at round {}",
            i + 1
        );
        nj = req_nj
            + previous_microwatts * i128::from(applied - a.ms)
            + i128::from(b.present_ma * b.present_mv) * i128::from(b.ms - applied);
        ensure!(
            m.energy_mwh == read_mwh(nj) && m.soc_percent == read_soc(b.ms, nj),
            "integrated meter or SOC mismatch at round {}",
            i + 1
        );
        t = b.ms;
        last_ma = b.present_ma;
        previous_limit = b.limit_ma;
    }
    ensure!(read_mwh(nj) == r.total_mwh, "integrated total differs");
    Ok(())
}
