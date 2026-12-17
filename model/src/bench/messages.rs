//! Inspect the actual in-memory EXI documents. No external traffic or binary dumps.
use super::{hardware::Plant, Config, Scenario, Standard, Trace};
use anyhow::{anyhow, bail, ensure, Context, Result};
use iso15118::{
    app_protocol::{SupportedAppProtocolReq as Offer, SupportedAppProtocolRes as Choice},
    exi::ExiDocument,
    message::Message,
    session::{Flow, Security},
    v2gtp::{self as alt, PayloadType},
};

pub(super) fn payload(bytes: &[u8]) -> Result<&[u8]> {
    let (header, body, remaining) =
        alt::split_frame(bytes, 16_384).map_err(|e| anyhow!("V2GTP framing: {e:?}"))?;
    ensure!(
        header.payload_type == PayloadType::ExiEncodedV2gMessage && remaining.is_empty(),
        "expected exactly one V2GTP EXI message"
    );
    Ok(body)
}

/// The SECC host answers only the application protocol selected for this closed bench.
/// EVCC handshake is generated and read by Donar, the SECC handshake by the second codec.
pub(super) fn select(config: Config, packet: &[u8]) -> Result<Vec<u8>> {
    let req = Offer::from_bytes(payload(packet)?)?;
    req.validate()?;
    let selected = if config.scenario == Scenario::NoCommon {
        match config.standard {
            Standard::Din => Standard::Iso2,
            Standard::Iso2 => Standard::Din,
        }
    } else {
        config.standard
    };
    let response = req
        .negotiate(selected.protocol())
        .map_or_else(Choice::reject, Choice::accept);
    response.validate()?;
    let exi = response.to_vec()?;
    let mut result = vec![0; alt::HEADER_LEN + exi.len()];
    alt::write_frame(PayloadType::ExiEncodedV2gMessage, &exi, &mut result)
        .map_err(|e| anyhow!("SAP frame: {e:?}"))?;
    Ok(result)
}

pub(super) struct Inspector {
    profile: Standard,
    sid: Option<Vec<u8>>,
    waiting: Option<&'static str>,
    flow: Option<Flow>,
}
impl Inspector {
    pub fn new(profile: Standard) -> Self {
        Self {
            profile,
            sid: None,
            waiting: None,
            flow: Flow::new(profile.protocol(), Security::None),
        }
    }
    pub fn observe(
        &mut self,
        t: &mut Trace,
        req: bool,
        sap: bool,
        packet: &[u8],
        meter: &Plant,
    ) -> Result<()> {
        let body = payload(packet)?;
        #[cfg(all(test, pilot_reference))]
        super::reference::compare(self.profile, sap, body)?;
        let (name, info) = if sap {
            let m = Message::decode(None, PayloadType::ExiEncodedV2gMessage, body)?;
            let detail = match &m {
                Message::AppProtocolReq(v) => {
                    v.validate()?;
                    ensure!(v.app_protocols.len() == 1, "expected a single offer");
                    v.app_protocols[0].protocol_namespace.to_string()
                }
                Message::AppProtocolRes(v) => {
                    v.validate()?;
                    format!("{:?}", v.response_code)
                }
                _ => bail!("not a handshake"),
            };
            t.checks += 1;
            (m.name(), detail)
        } else {
            let mut scratch = vec![0; 32768];
            let arena = exi::Arena::new(&mut scratch);
            let (sid, summary) = match self.profile {
                Standard::Din => {
                    let doc = din70121::def::V2gMessage::decode(body, &arena)
                        .map_err(|e| anyhow!("DIN document: {e:?}"))?;
                    t.ledger
                        .din(doc.body.body_element.context("missing DIN body")?, meter)?;
                    (
                        doc.header.session_id,
                        din_info(doc.body.body_element.context("empty DIN body")?, meter)?,
                    )
                }
                Standard::Iso2 => {
                    let doc = iso15118_2::def::V2gMessage::decode(body, &arena)
                        .map_err(|e| anyhow!("ISO2 document: {e:?}"))?;
                    t.ledger
                        .iso(doc.body.body_element.context("missing ISO2 body")?, meter)?;
                    let summary =
                        iso_info(doc.body.body_element.context("empty ISO2 body")?, meter)?;
                    let check = Message::decode(
                        Some(self.profile.protocol()),
                        PayloadType::ExiEncodedV2gMessage,
                        body,
                    )
                    .with_context(|| format!("independent EXI decoder on {}", summary.0))?;
                    ensure!(
                        check.name() == summary.0,
                        "independent message name mismatch: {} vs {}",
                        check.name(),
                        summary.0
                    );
                    ensure!(check.is_request() == req, "independent direction mismatch");
                    if req {
                        let flow = self
                            .flow
                            .as_mut()
                            .context("missing ISO2 sequence checker")?;
                        flow.accept(&check).map_err(|e| {
                            anyhow!("independent sequence check for {}: {e:?}", summary.0)
                        })?;
                    }
                    t.checks += 1;
                    (doc.header.session_id, summary)
                }
            };
            match summary.0 {
                "SessionSetupReq" => ensure!(
                    self.sid.is_none() && !sid.is_empty() && sid.iter().all(|v| *v == 0),
                    "new session must start at zero"
                ),
                "SessionSetupRes" => {
                    ensure!(
                        self.sid.is_none() && sid.len() == 8 && sid.iter().any(|v| *v != 0),
                        "session not assigned"
                    );
                    self.sid = Some(sid.to_vec())
                }
                _ => ensure!(self.sid.as_deref() == Some(sid), "session id changed"),
            }
            summary
        };
        if req {
            ensure!(self.waiting.is_none(), "overlapping requests");
            self.waiting = Some(
                name.strip_suffix("Req")
                    .context("unexpected request name")?,
            );
        } else {
            let stem = name
                .strip_suffix("Res")
                .context("unexpected response name")?;
            ensure!(
                self.waiting.take() == Some(stem),
                "unexpected response: {name}"
            );
        }
        t.frames += 1;
        let (from, to) = if req {
            ("EVCC", "SECC")
        } else {
            ("SECC", "EVCC")
        };
        t.row(
            if sap { "SAP" } else { "V2G" },
            from,
            to,
            name,
            packet.len(),
            info,
        );
        Ok(())
    }
    pub fn closed(&self) -> bool {
        self.waiting.is_none()
            && self.sid.is_some()
            && self.flow.as_ref().is_none_or(|f| f.is_finished())
    }
}

type Summary = (&'static str, String);
macro_rules! describe {
    ($body:expr,$meter:expr,$payreq:ident,$payres:ident,$authreq:ident,$authres:ident,$start:expr) => {{
        match $body {
            B::SessionSetupReq(_) => ("SessionSetupReq", "new".into()),
            B::SessionSetupRes(v) => ("SessionSetupRes", format!("{:?}", v.response_code)),
            B::ServiceDiscoveryReq(_) => ("ServiceDiscoveryReq", String::new()),
            B::ServiceDiscoveryRes(v) => ("ServiceDiscoveryRes", format!("{:?}", v.response_code)),
            B::$payreq(_) => (stringify!($payreq), "EIM".into()),
            B::$payres(v) => (stringify!($payres), format!("{:?}", v.response_code)),
            B::$authreq(_) => (stringify!($authreq), String::new()),
            B::$authres(v) => (
                stringify!($authres),
                format!("{:?} / {:?}", v.response_code, v.evse_processing),
            ),
            B::ChargeParameterDiscoveryReq(_) => ("ChargeParameterDiscoveryReq", "DC".into()),
            B::ChargeParameterDiscoveryRes(v) => (
                "ChargeParameterDiscoveryRes",
                format!("{:?} / {:?}", v.response_code, v.evse_processing),
            ),
            B::CableCheckReq(_) => ("CableCheckReq", String::new()),
            B::CableCheckRes(v) => (
                "CableCheckRes",
                format!("{:?} / {:?}", v.response_code, v.evse_processing),
            ),
            B::PreChargeReq(v) => (
                "PreChargeReq",
                format!("{:.1} V", v.ev_target_voltage.to_f64()),
            ),
            B::PreChargeRes(v) => {
                ensure!(
                    (v.evse_present_voltage.to_f64() - $meter.indicated_v()).abs() < 0.01,
                    "reported precharge differs from model"
                );
                (
                    "PreChargeRes",
                    format!(
                        "{:?} / {:.1} V",
                        v.response_code,
                        v.evse_present_voltage.to_f64()
                    ),
                )
            }
            B::PowerDeliveryReq(v) => ("PowerDeliveryReq", ($start)(v).to_string()),
            B::PowerDeliveryRes(v) => ("PowerDeliveryRes", format!("{:?}", v.response_code)),
            B::CurrentDemandReq(v) => {
                ensure!(
                    v.dc_ev_status.evresssoc == $meter.soc() as i8,
                    "EVCC SOC differs from the virtual battery"
                );
                (
                    "CurrentDemandReq",
                    format!(
                        "{:.1} V / {:.1} A / SOC {}%",
                        v.ev_target_voltage.to_f64(),
                        v.ev_target_current.to_f64(),
                        v.dc_ev_status.evresssoc
                    ),
                )
            }
            B::CurrentDemandRes(v) => {
                ensure!(
                    (v.evse_present_voltage.to_f64() - $meter.indicated_v()).abs() < 0.01
                        && (v.evse_present_current.to_f64() - $meter.current_a).abs() < 0.01,
                    "reported delivery differs from model"
                );
                (
                    "CurrentDemandRes",
                    format!(
                        "{:?} / {:.1} V / {:.1} A / {:?}",
                        v.response_code,
                        v.evse_present_voltage.to_f64(),
                        v.evse_present_current.to_f64(),
                        v.dc_evse_status.evse_status_code
                    ),
                )
            }
            B::WeldingDetectionReq(_) => ("WeldingDetectionReq", String::new()),
            B::WeldingDetectionRes(v) => (
                "WeldingDetectionRes",
                format!(
                    "{:?} / {:.1} V",
                    v.response_code,
                    v.evse_present_voltage.to_f64()
                ),
            ),
            B::SessionStopReq(_) => ("SessionStopReq", String::new()),
            B::SessionStopRes(v) => ("SessionStopRes", format!("{:?}", v.response_code)),
            _ => bail!("outside the closed DC profile"),
        }
    }};
}
fn din_info(body: din70121::def::BodyElementChoice<'_>, meter: &Plant) -> Result<Summary> {
    use din70121::def::BodyElementChoice as B;
    Ok(describe!(
        body,
        meter,
        ServicePaymentSelectionReq,
        ServicePaymentSelectionRes,
        ContractAuthenticationReq,
        ContractAuthenticationRes,
        |v: din70121::body::PowerDeliveryReq<'_>| if v.ready_to_charge_state {
            "Start"
        } else {
            "Stop"
        }
    ))
}
fn iso_info(body: iso15118_2::body::BodyElementChoice<'_>, meter: &Plant) -> Result<Summary> {
    use iso15118_2::body::BodyElementChoice as B;
    Ok(describe!(
        body,
        meter,
        PaymentServiceSelectionReq,
        PaymentServiceSelectionRes,
        AuthorizationReq,
        AuthorizationRes,
        |v: iso15118_2::body::PowerDeliveryReq<'_>| format!("{:?}", v.charge_progress)
    ))
}
