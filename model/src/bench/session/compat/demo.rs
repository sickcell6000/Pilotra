//! Fixed DC demo, paired to the in-process station only. The EVCC negotiation
//! machine owns setup through the first PowerDelivery request. At that point
//! the demo loop has different set points and stop rules from the generic
//! driver's loop. Only semantic samples leave the session.
use super::*;
use crate::bench::messages::payload;

#[derive(Default)]
pub(super) struct Demo {
    established: Option<[u8; 8]>,
    tuple: Option<u8>,
}
#[derive(Debug)]
pub(super) struct ReadingAtReply {
    pub(super) verdict: Decision,
    pub(super) dv: Option<u16>,
    pub(super) da: Option<u16>,
}
fn tenths(v: f64) -> Result<u16> {
    let fixed = (v * 10.).round() as u16;
    ensure!(
        (f64::from(fixed) - v * 10.).abs() < 1e-6,
        "outside fixed demo units"
    );
    Ok(fixed)
}
fn accepted() -> ReadingAtReply {
    ReadingAtReply {
        verdict: Decision::Accepted,
        dv: None,
        da: None,
    }
}

macro_rules! demand {
    ($s:expr) => {{
        let power = PhysicalValue::from_f64(20000., UnitSymbol::W);
        let voltage = PhysicalValue::from_f64(270., UnitSymbol::V);
        let current = PhysicalValue::from_f64(10., UnitSymbol::A);
        B::CurrentDemandReq(CurrentDemandReq {
            dc_ev_status: $s,
            ev_target_current: current,
            ev_target_voltage: voltage,
            ev_maximum_voltage_limit: Some(voltage),
            ev_maximum_current_limit: Some(current),
            ev_maximum_power_limit: Some(power),
            bulk_charging_complete: None,
            charging_complete: false,
            remaining_time_to_full_so_c: None,
            remaining_time_to_bulk_so_c: None,
        })
    }};
}
macro_rules! encode {
    ($sid:expr,$item:expr,$bytes:expr) => {{
        let message = V2gMessage {
            header: MessageHeader {
                session_id: $sid,
                notification: None,
                signature: None,
            },
            body: Body {
                body_element: Some($item),
            },
        };
        message
            .encode(&mut $bytes[v2gtp::HEADER_LEN..])
            .map_err(|e| anyhow!("demo EXI: {e:?}"))?
    }};
}
impl Demo {
    pub(super) fn started(&mut self, event: Notice) -> Result<()> {
        if let Notice::SessionSetUp { session_id } = event {
            ensure!(self.established.replace(session_id).is_none());
        }
        Ok(())
    }

    // The ISO2 schedule has to be the one offered by this pair. The DIN
    // variant only has a tuple in the optional profile at the start.
    pub(super) fn read(
        &mut self,
        profile: Standard,
        stage: Stage,
        packet: &[u8],
    ) -> Result<ReadingAtReply> {
        if stage == Stage::Protocol {
            return Ok(accepted());
        }
        let doc = payload(packet)?;
        let mut scratch = [0u8; 32768];
        let arena = exi::Arena::new(&mut scratch);
        let mut value = accepted();
        macro_rules! read_one {
            ($schema:ident,$path:path,$payment:ident,$auth:ident,$tuple:ident) => {{
                use $path as B;
                use $schema::types::{DcEvseStatusCode, EvseProcessing, ResponseCode, UnitSymbol};
                let m = $schema::def::V2gMessage::decode(doc, &arena)
                    .map_err(|e| anyhow!("demo decode {e:?}"))?;
                if let Some(token) = &self.established {
                    ensure!(token == &m.header.session_id);
                }
                let code = match (stage, m.body.body_element.context("response body")?) {
                    (Stage::Session, B::SessionSetupRes(v)) => {
                        ensure!(v.response_code == ResponseCode::OkNewSessionEstablished);
                        return Ok(value);
                    }
                    (Stage::Service, B::ServiceDiscoveryRes(v)) => v.response_code,
                    (Stage::Payment, B::$payment(v)) => v.response_code,
                    (Stage::Authorize, B::$auth(v)) => {
                        if v.evse_processing != EvseProcessing::Finished {
                            value.verdict = Decision::Pending;
                        }
                        v.response_code
                    }
                    (Stage::Parameters, B::ChargeParameterDiscoveryRes(v)) => {
                        if v.evse_processing != EvseProcessing::Finished {
                            value.verdict = Decision::Pending;
                        } else {
                            $tuple!(self, v);
                        }
                        v.response_code
                    }
                    (Stage::Cable, B::CableCheckRes(v)) => {
                        if v.evse_processing != EvseProcessing::Finished {
                            value.verdict = Decision::Pending;
                        }
                        v.response_code
                    }
                    (Stage::Precharge, B::PreChargeRes(v)) => {
                        ensure!(
                            Option::<UnitSymbol>::from(v.evse_present_voltage.unit)
                                == Some(UnitSymbol::V)
                        );
                        value.dv = Some(tenths(v.evse_present_voltage.to_f64())?);
                        v.response_code
                    }
                    (Stage::Start | Stage::Stop, B::PowerDeliveryRes(v)) => v.response_code,
                    (Stage::Demand, B::CurrentDemandRes(v)) => {
                        value.dv = Some(tenths(v.evse_present_voltage.to_f64())?);
                        value.da = Some(tenths(v.evse_present_current.to_f64())?);
                        match v.dc_evse_status.evse_status_code {
                            DcEvseStatusCode::EvseShutdown => value.verdict = Decision::Shutdown,
                            DcEvseStatusCode::EvseReady => {}
                            _ => bail!("unexpected station delivery status"),
                        }
                        v.response_code
                    }
                    (Stage::Welding, B::WeldingDetectionRes(v)) => {
                        value.dv = Some(tenths(v.evse_present_voltage.to_f64())?);
                        v.response_code
                    }
                    (Stage::End, B::SessionStopRes(v)) => v.response_code,
                    _ => bail!("response outside fixed demonstration at {stage:?}"),
                };
                ensure!(
                    code == ResponseCode::Ok,
                    "{stage:?} was not accepted ({code:?})"
                );
            }};
        }
        macro_rules! din_tuple {
            ($d:expr,$v:expr) => {{
                let _ = &$v;
            }};
        }
        macro_rules! iso_tuple {
            ($d:expr,$v:expr) => {{
                use iso15118_2::body::SaSchedulesChoice;
                let SaSchedulesChoice::SaScheduleList(list) =
                    $v.sa_schedules.context("missing station schedules")?;
                $d.tuple = Some(
                    list.sa_schedule_tuple
                        .first()
                        .context("empty schedule")?
                        .sa_schedule_tuple_id,
                );
            }};
        }
        match profile {
            Standard::Din => read_one!(
                din70121,
                din70121::def::BodyElementChoice,
                ServicePaymentSelectionRes,
                ContractAuthenticationRes,
                din_tuple
            ),
            Standard::Iso2 => read_one!(
                iso15118_2,
                iso15118_2::body::BodyElementChoice,
                PaymentServiceSelectionRes,
                AuthorizationRes,
                iso_tuple
            ),
        };
        Ok(value)
    }

    pub(super) fn next(&self, profile: Standard, stage: Stage, p: &Plant) -> Result<Vec<u8>> {
        let mut bytes = vec![0u8; BUFFER];
        let token = self.established.as_ref().context("setup incomplete")?;
        let soc = p.soc() as i8;
        let n = match profile {
            Standard::Din => {
                use din70121::{
                    body::*,
                    def::{Body, BodyElementChoice as B, V2gMessage},
                    header::MessageHeader,
                    types::*,
                };
                let status = DcEvStatus {
                    ev_ready: stage == Stage::Demand,
                    ev_cabin_conditioning: None,
                    evress_conditioning: None,
                    ev_error_code: DcEvErrorCode::NoError,
                    evresssoc: soc,
                };
                let item = match stage {
                    Stage::Demand => demand!(status),
                    Stage::Stop => B::PowerDeliveryReq(PowerDeliveryReq {
                        ready_to_charge_state: false,
                        charging_profile: None,
                        ev_power_delivery_parameter: Some(EvPowerDeliveryParameterChoice::Dc(
                            DcEvPowerDeliveryParameter {
                                dc_ev_status: status,
                                bulk_charging_complete: None,
                                charging_complete: true,
                            },
                        )),
                    }),
                    Stage::Welding => B::WeldingDetectionReq(WeldingDetectionReq {
                        dc_ev_status: status,
                    }),
                    Stage::End => B::SessionStopReq(SessionStop {}),
                    _ => bail!("outside demonstration tail"),
                };
                encode!(token, item, bytes)
            }
            Standard::Iso2 => {
                use iso15118_2::{
                    body::{BodyElementChoice as B, *},
                    def::V2gMessage,
                    header::MessageHeader,
                    types::*,
                };
                let status = DcEvStatus {
                    ev_ready: stage == Stage::Demand,
                    ev_error_code: DcEvErrorCode::NoError,
                    evresssoc: soc,
                };
                let item = match stage {
                    Stage::Demand => demand!(status),
                    Stage::Stop => B::PowerDeliveryReq(PowerDeliveryReq {
                        charge_progress: ChargeProgress::Stop,
                        sa_schedule_tuple_id: self.tuple.context("no agreed schedule")?,
                        charging_profile: None,
                        ev_power_delivery_parameter: Some(EvPowerDeliveryParameterChoice::Dc(
                            DcEvPowerDeliveryParameter {
                                dc_ev_status: status,
                                bulk_charging_complete: None,
                                charging_complete: true,
                            },
                        )),
                    }),
                    Stage::Welding => B::WeldingDetectionReq(WeldingDetectionReq {
                        dc_ev_status: status,
                    }),
                    Stage::End => B::SessionStopReq(SessionStopReq {
                        charging_session: ChargingSession::Terminate,
                    }),
                    _ => bail!("outside demonstration tail"),
                };
                encode!(token, item, bytes)
            }
        };
        v2gtp::write_header(&mut bytes, v2gtp::PayloadType::SAP, n)
            .map_err(|e| anyhow!("frame length: {e:?}"))?;
        bytes.truncate(n + v2gtp::HEADER_LEN);
        Ok(bytes)
    }
}
