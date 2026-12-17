//! Traditional Chinese views of closed simulator data. No input fields are HTML.
use super::{Outcome, Row, Run, Scenario};
use std::fmt::Write;
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
/// Terminal descriptions may contain commas in nested debug views.
pub fn csv_text(value: &str) -> String {
    if value.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

pub fn title(s: Scenario) -> &'static str {
    match s {
        Scenario::Normal => "Normal charging · EV stop",
        Scenario::Demo => "pyPLC demo battery · 20% to 98%",
        Scenario::Immediate => "Completes on first poll",
        Scenario::Patient => "Repeated waits for authorization, parameters and cable check",
        Scenario::AuthTimeout => "External authorization wait timeout",
        Scenario::ParameterTimeout => "Supply parameter wait timeout",
        Scenario::CableTimeout => "Cable check wait timeout",
        Scenario::Feedback => "Delayed lock and closure feedback",
        Scenario::Taper => "Stepped current taper near target",
        Scenario::Derating => "Temporary charger derating and recovery",
        Scenario::Ramp => "Slower virtual precharge",
        Scenario::Custom => "Custom battery and current limits",
        Scenario::TargetSoc => "Short test · 10 Wh short of 80%",
        Scenario::Full => "Long test · charge from 40% to 80%",
        Scenario::LockTimeout => "Connector lock timeout",
        Scenario::ContactorTimeout => "No contactor closure confirmation",
        Scenario::CableRejected => "Cable check not passed",
        Scenario::PrechargeTimeout => "Precharge voltage not reached",
        Scenario::Limited => "Charger current limit 24 A",
        Scenario::StationStop => "Normal charging · charger stop",
        Scenario::Denied => "External authorization denied",
        Scenario::SdpRetry => "No response to first discovery",
        Scenario::NoCommon => "No common protocol on both sides",
        Scenario::NoLink => "No response on PLC channel",
        Scenario::Unplug => "CP lost while charging",
        Scenario::Timeout => "Current request wait timeout",
        Scenario::HeavyCp => "CP load too heavy",
    }
}
pub fn stage(r: &Row) -> &'static str {
    match r.layer {
        "SAP" | "V2G" => "app",
        "SLAC" | "SDP" | "TCP" | "IPv6" => "link",
        _ => "local",
    }
}
pub fn status(r: &Run) -> String {
    let ok = r.outcome == Outcome::Completed;
    let result = match r.outcome {
        Outcome::Completed => "Normal end",
        Outcome::NoProtocol => "No common protocol",
        Outcome::AuthorizationDenied => "Authorization denied",
        Outcome::CableCheckFailed => "Cable check failed",
        Outcome::TimedOut => "Wait timed out",
        Outcome::PilotLost => "CP lost",
        Outcome::PilotOutOfRange => "CP voltage out of range",
        Outcome::NoLink => "Pairing not completed",
    };
    format!(
        r#"<strong class="{}">{} (as expected)</strong><b>{}</b><span>Virtual time <b>{:.3} s</b></span><span>Application messages <b>{}</b></span><span>Current responses <b>{} rounds</b></span>"#,
        if ok { "" } else { "stop" },
        result,
        r.config.standard.name(),
        r.elapsed_ms as f64 / 1000.,
        r.v2g_frames,
        r.samples.len()
    )
}
pub fn item(i: usize, r: &Row, selected: bool) -> String {
    let (class, direction) = match r.from {
        "EVCC" => ("fwd", "EVCC to SECC"),
        "SECC" => ("rev", "SECC to EVCC"),
        _ => ("local", "Local"),
    };
    let label = if class == "local" {
        format!("{} · {}", r.layer, r.name)
    } else {
        r.name.clone()
    };
    let count = if r.bytes == 0 {
        "—".into()
    } else {
        r.bytes.to_string()
    };
    format!(
        r#"<button class="msg {class}" id="r{i}" data-row="{i}" aria-current="{selected}" aria-label="{} ms {direction} {}"><time>{}</time><span class="path"><span>{}</span></span><small>{count}</small></button>"#,
        r.ms,
        escape(&label),
        r.ms,
        escape(&label)
    )
}
fn explanation(name: &str) -> &'static str {
    let key = name
        .strip_suffix("Req")
        .or_else(|| name.strip_suffix("Res"))
        .unwrap_or(name);
    match key {
        "CM_SLAC_PARM.REQ" | "CM_SLAC_PARM.CNF" => "Both sides confirm the parameters for signal-attenuation pairing.",
        "CM_START_ATTEN_CHAR.IND" | "CM_MNBC_SOUND.IND" => {
            "The virtual EV side sends pairing sounding messages. Attenuation values come from the simulated channel; no physical PLC waveform is used."
        }
        "CM_ATTEN_CHAR.IND" | "CM_ATTEN_CHAR.RSP" => {
            "Simulated attenuation results are exchanged to confirm that both sides are on the same virtual link."
        }
        "CM_SLAC_MATCH.REQ" | "CM_SLAC_MATCH.CNF" | "LinkReady" => {
            "After pairing, wait for the data link to be ready. Service discovery starts only after both endpoints confirm."
        }
        "SECCDiscovery" => "The EV side discovers the charger over IPv6 and UDP. The charger returns the virtual endpoint used in this simulation.",
        "Established" => "The virtual TCP three-way handshake is complete; both independent network stacks have entered Established.",
        "supportedAppProtocol" => {
            "The EV side offers its supported protocols and the charger decides which to accept. Later messages must use the agreed EXI format."
        }
        "SessionSetup" | "SessionAssigned" => {
            "A new communication session is set up. Every later message is checked against this session ID."
        }
        "ServiceDiscovery" => "The EV side queries the charging services and payment options offered by the charger.",
        "PaymentServiceSelection" | "ServicePaymentSelection" => {
            "Selects the charging service and external authorization method. The local simulation does not connect to any payment system."
        }
        "ContractAuthentication" | "Authorization" | "Authorized" => {
            "Waits for the simulated external authorization decision. Ongoing means not yet complete; the EV side queries again later."
        }
        "ChargeParameterDiscovery" => "Exchanges the DC charging conditions and power limits acceptable to the vehicle and the charger.",
        "CableCheck" | "CableChecked" => "Waits for the simulated insulation check to finish. No physical insulation measurement is made here.",
        "PreCharge" => "The virtual power supply ramps up the voltage. The EV side decides whether precharge is complete from the inlet voltage in the model.",
        "PowerDelivery" | "DeliveryStarted" => "Both sides use PowerDelivery to confirm start or stop of simulated power delivery.",
        "CurrentDemand" => "The EV side requests voltage and current within both limits. The output values reported by the charger are compared with the virtual meter.",
        "WeldingDetection" => "After the virtual contactors open, the EV side confirms that the voltage reported by the charger has dropped.",
        "SessionStop" => "The EV side requests session termination and the charger confirms. Both sides must complete the stop procedure to pass.",
        "FIN" | "Closed" => "Checks the termination state on both sides and releases the virtual connection used in this simulation.",
        "Invalid" => "At the configured sampling time the CP voltage was not within the state B range; further communication was stopped.",
        "A" => "CP not connected. Power output stays off.",
        "B" => "Connected but not ready. 5% PWM indicates digital communication is available.",
        "C" => "The virtual EV side is ready. This state alone does not turn on the simulated output.",
        "LocalStop" | "CurrentZero" | "ContactorsOpened" | "PowerOff" => {
            "Stops the simulated current and confirms the virtual output is off."
        }
        "LockRequested" | "Locked" | "Unlocked" => {
            "The connector must complete the virtual lock before entering state C. It is unlocked only after the simulated output is off."
        }
        "Sequence" => "The EV side has not received confirmation from the simulated mechanism. The wait expired and this session ends.",
        "Ongoing" => "The waiting stage has timed out. The EV side ends this session and clears the virtual output.",
        "ClosureRequested" => "Precharge complete. The EV side waits for the model to confirm the contactors have closed.",
        "TargetReached" => {
            "The EV side stops charging on the first report that reaches the target. The default model integrates energy; the pyPLC demo mode estimates the percentage from time."
        }
        "ContactorsClosed" => "The virtual contactors close only after the model confirms authorization, cable check and precharge succeeded.",
        "FailClosed" | "Abort" | "PeerClosed" | "NoLink" | "LinkStalled" | "Response" => {
            "Communication or authorization was not completed. The simulator ends this attempt and clears the virtual output."
        }
        "SdpRetry" => "The first discovery got no response. After the virtual timer expires, the EV side retries.",
        "NetworkSummary" => "Counts transport and acknowledgment packets inside the virtual network. This number is larger than the application message count.",
        _ => "Recorded by the offline simulator.",
    }
}
pub fn detail(run: &Run, i: usize) -> String {
    let r = &run.rows[i];
    let direction = match r.from {
        "EVCC" => "EVCC → SECC",
        "SECC" => "SECC → EVCC",
        _ => "Local event",
    };
    let size = if r.bytes == 0 {
        String::new()
    } else {
        format!(" · {} B", r.bytes)
    };
    let mut data = if r.info.is_empty() {
        String::new()
    } else {
        format!("<span class=readout>{}</span>", escape(&r.info))
    };
    if r.name == "CurrentDemandRes" {
        if let Ok(index) = run.samples.binary_search_by_key(&r.ms, |sample| sample.ms) {
            let s = &run.samples[index];
            write!(
                data,
                "<span class=sample>Round {} · SOC {}% · cumulative {:.3} Wh</span>",
                index + 1,
                s.soc_percent,
                s.energy_mwh as f64 / 1000.
            )
            .unwrap();
        }
    }
    let states = if let Some(state) = r.state.and_then(|ix| run.states.get(ix)) {
        format!(
            r#"<div class="states"><span>State when sent</span><div><b>EVCC</b> {}</div><div><b>SECC</b> {}</div></div>"#,
            escape(&state.evcc),
            escape(&state.secc)
        )
    } else {
        String::new()
    };
    format!(
        r#"<div class="headline"><b class="{}">{direction}</b><span>{} · {} ms{size}</span></div><h3>{}</h3>{data}<p class="note">{}</p>{states}"#,
        if r.from == "SECC" { "rev" } else { "" },
        r.layer,
        r.ms,
        escape(&r.name),
        explanation(&r.name)
    )
}
pub fn meter(r: &Run) -> String {
    if r.samples.is_empty() {
        if r.config.scenario == Scenario::Timeout {
            return format!("<p class=empty>The EV side never received the first current response; nothing to plot.</p><p class=empty>During the wait the virtual power supply accumulated <b>{:.3} Wh</b>. This value is computed by the charger-side model.</p>",r.total_mwh as f64/1000.);
        }
        return "<p class=empty>This simulation ended before the current loop.</p>".into();
    }
    let last = r.samples.last().unwrap();
    let top = r.samples.iter().map(|s| s.milliamps).max().unwrap();
    let energy = if last.energy_mwh >= 1_000_000 {
        format!("{:.3} kWh", last.energy_mwh as f64 / 1_000_000.)
    } else {
        format!("{:.3} Wh", last.energy_mwh as f64 / 1000.)
    };
    let mut html = format!(
        r#"<div class="numbers"><span>Reported voltage<b>{:.0} V</b></span><span>Peak current<b>{:.0} A</b></span><span>Final cumulative energy<b>{energy}</b></span></div>"#,
        last.millivolts as f64 / 1000.,
        top as f64 / 1000.
    );
    if r.config.scenario == Scenario::Full {
        // SOC changes carry more information than a nearly constant current over 30,191 rounds.
        let mut steps = String::from("M38 115");
        let mut previous = 40;
        for s in &r.samples {
            if s.soc_percent != previous {
                let x = 38. + 310. * s.ms as f64 / r.elapsed_ms as f64;
                let y = 115. - (f64::from(s.soc_percent) - 40.) * 2.5;
                write!(steps, "H{x:.2}V{y:.2}").unwrap();
                previous = s.soc_percent;
            }
        }
        let seconds = r.elapsed_ms / 1000;
        write!(html,r##"<svg viewBox="0 0 360 142" role="img" aria-label="Simulated battery charge rising over time from forty to eighty percent">
        <g stroke="#d2ddea" fill="none"><path d="M38 15H348M38 65H348M38 115H348" stroke-dasharray="3 4"/></g>
        <text y="19">80%</text><text y="69">60%</text><text y="119">40%</text>
        <path fill="#e3f5ef" d="{steps}V115Z"/><path d="{steps}" stroke="#087660" stroke-width="2" fill="none"/>
        <line id="marker" x1="0" x2="0" y1="12" y2="115" stroke="#2351c2" stroke-width="2"/>
        <text x="38" y="137">0 min</text><text x="348" y="137" text-anchor="end">{} min {} s</text></svg>
        <p>Battery model 40 kWh · SOC 40% → 80%</p>
        <p>The green line shows the integer charge level at each round response. The blue line marks the selected event and moves with the timeline on the left.</p>"##,seconds/60,seconds%60).unwrap();
        return html;
    }
    html.push_str(r##"<svg viewBox="0 0 360 142" role="img" aria-label="Reported current per round, vertical axis in amperes"><g stroke="#d2ddea" fill="none"><path d="M32 15H350M32 65H350M32 115H350" stroke-dasharray="3 4"/></g><text x="1" y="19">50 A</text><text x="1" y="69">25 A</text><text x="1" y="119">0 A</text>"##);
    let count = r.samples.len();
    let mut path = String::new();
    let mut dots = String::new();
    for (i, v) in r.samples.iter().enumerate() {
        if i > 0 && i + 1 < count && count > 300 && v.milliamps == r.samples[i - 1].milliamps {
            continue;
        }
        let x = 32. + 318. * i as f64 / (count - 1).max(1) as f64;
        let y = 115. - v.milliamps as f64 / 500.;
        if i == 0 {
            write!(path, "M{x:.2} {y:.2}").unwrap()
        } else {
            write!(path, "H{x:.2}V{y:.2}").unwrap()
        }
        if count <= 30 || i == count - 1 {
            write!(dots,r##"<circle cx="{x:.2}" cy="{y:.2}" r="3.4" fill="#096856"><title>{} ms / {:.1} A</title></circle>"##,v.ms,v.milliamps as f64/1000.).unwrap()
        }
    }
    let end = if count > 1 {
        format!(r#"<text x="350" y="137" text-anchor="end">Round {count}</text>"#)
    } else {
        String::new()
    };
    let start = r.config.equipment.soc_pct();
    write!(html,r##"<path d="{path}" stroke="#087660" stroke-width="2.5" fill="none"/>{dots}<text x="32" y="137">Round 1</text>{end}</svg><p>Battery model 40 kWh · SOC {start}% → {}%</p><p>Current per round is taken from the CurrentDemand responses. Energy is integrated over simulated time; reported SOC is rounded to an integer.</p>"##,last.soc_percent).unwrap();
    html
}
pub fn checks(r: &Run) -> String {
    let mut h = String::new();
    for (k, v) in [
        ("Protocol", r.config.standard.name().into()),
        ("Test scenario", title(r.config.scenario).into()),
        (
            "EV and charger current limits",
            format!(
                "{} A / {} A",
                r.config.equipment.vehicle_a, r.config.equipment.station_a
            ),
        ),
        ("EVCC", r.evcc_end.clone()),
        ("SECC", r.secc_end.clone()),
        ("Stream reads", r.stream_reads.to_string()),
        (
            "Power model cumulative energy",
            format!("{:.3} Wh", r.total_mwh as f64 / 1000.),
        ),
        (
            "Cross-decoding",
            format!("{} / {} frames", r.independent_decodes, r.v2g_frames),
        ),
        (
            "Virtual power supply",
            if r.power_off {
                "Off"
            } else {
                "Not off"
            }
            .into(),
        ),
    ] {
        write!(
            h,
            r#"<div class="data"><span>{k}</span><b>{}</b></div>"#,
            escape(&v)
        )
        .unwrap();
    }
    h.push_str("<p>Uses the EIM external authorization model. SLAC, IPv6, UDP, TCP and EXI run offline, without real PLC carrier, TLS or hardware verification. Cross-decoding counts the SAP and ISO 15118-2 messages checked by a second Rust decoder.</p>");
    h
}
