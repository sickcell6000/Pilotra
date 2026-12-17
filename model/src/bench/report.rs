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
        Scenario::Normal => "正常充電 · 車端停止",
        Scenario::Demo => "pyPLC 示範電池 · 20% 到 98%",
        Scenario::Immediate => "首次輪詢即完成",
        Scenario::Patient => "授權、參數與電纜檢查多次等待",
        Scenario::AuthTimeout => "等候外部授權逾時",
        Scenario::ParameterTimeout => "等候供電參數逾時",
        Scenario::CableTimeout => "等候電纜檢查逾時",
        Scenario::Feedback => "延遲收到鎖定與閉合回報",
        Scenario::Taper => "電池接近目標時分段降流",
        Scenario::Derating => "樁端暫時降流與恢復",
        Scenario::Ramp => "較慢的虛擬預充",
        Scenario::Custom => "自訂電池與電流上限",
        Scenario::TargetSoc => "短測試 · 距 80% 差 10 Wh",
        Scenario::Full => "長測試 · 從 40% 充到 80%",
        Scenario::LockTimeout => "接頭鎖定逾時",
        Scenario::ContactorTimeout => "接觸器無閉合確認",
        Scenario::CableRejected => "電纜檢查未通過",
        Scenario::PrechargeTimeout => "預充電壓未達標",
        Scenario::Limited => "樁端電流上限 24 A",
        Scenario::StationStop => "正常充電 · 樁端停止",
        Scenario::Denied => "外部授權未通過",
        Scenario::SdpRetry => "首次探索未收到回覆",
        Scenario::NoCommon => "雙方無共同協定",
        Scenario::NoLink => "PLC 通道無回應",
        Scenario::Unplug => "充電中失去 CP",
        Scenario::Timeout => "電流請求等待逾時",
        Scenario::HeavyCp => "CP 負載過大",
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
        Outcome::Completed => "正常結束",
        Outcome::NoProtocol => "無共同協定",
        Outcome::AuthorizationDenied => "授權被拒",
        Outcome::CableCheckFailed => "電纜檢查失敗",
        Outcome::TimedOut => "等待逾時",
        Outcome::PilotLost => "CP 中斷",
        Outcome::PilotOutOfRange => "CP 電壓超界",
        Outcome::NoLink => "配對未完成",
    };
    format!(
        r#"<strong class="{}">{}　符合預期</strong><b>{}</b><span>虛擬時間 <b>{:.3} s</b></span><span>應用層訊息 <b>{}</b></span><span>電流回覆 <b>{} 輪</b></span>"#,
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
        "EVCC" => ("fwd", "EVCC 至 SECC"),
        "SECC" => ("rev", "SECC 至 EVCC"),
        _ => ("local", "本機"),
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
        "CM_SLAC_PARM.REQ" | "CM_SLAC_PARM.CNF" => "兩端確認訊號衰減配對的參數。",
        "CM_START_ATTEN_CHAR.IND" | "CM_MNBC_SOUND.IND" => {
            "虛擬車端發出配對測試訊息。衰減值由模擬通道提供，沒有使用實體 PLC 波形。"
        }
        "CM_ATTEN_CHAR.IND" | "CM_ATTEN_CHAR.RSP" => {
            "交換模擬衰減結果，確認雙方位於同一條虛擬連線。"
        }
        "CM_SLAC_MATCH.REQ" | "CM_SLAC_MATCH.CNF" | "LinkReady" => {
            "配對完成後等待數據鏈路就緒。兩個端點都確認後才開始服務探索。"
        }
        "SECCDiscovery" => "車端用 IPv6 與 UDP 探索樁端。樁端回傳此次模擬使用的虛擬端點。",
        "Established" => "虛擬 TCP 的三向交握已完成，兩個獨立網路堆疊都已進入 Established。",
        "supportedAppProtocol" => {
            "車端提出支援的協定，樁端決定能否採用。後續訊息必須使用雙方同意的 EXI 格式。"
        }
        "SessionSetup" | "SessionAssigned" => {
            "建立新的通訊會話。後續每一筆訊息都會核對這個會話的識別碼。"
        }
        "ServiceDiscovery" => "車端查詢樁端提供的充電服務與付款方式。",
        "PaymentServiceSelection" | "ServicePaymentSelection" => {
            "選取充電服務及外部授權方式。本機模擬不連接金流系統。"
        }
        "ContractAuthentication" | "Authorization" | "Authorized" => {
            "等待模擬的外部授權決定。Ongoing 表示尚未完成，車端稍後再次查詢。"
        }
        "ChargeParameterDiscovery" => "交換車輛與充電樁能接受的直流充電條件和功率上限。",
        "CableCheck" | "CableChecked" => "等待模擬絕緣檢查完成。此處沒有實體絕緣量測。",
        "PreCharge" => "虛擬電源逐步升壓。車端根據模型中的入口電壓決定是否完成預充。",
        "PowerDelivery" | "DeliveryStarted" => "兩端以 PowerDelivery 確認開始或停止模擬供電。",
        "CurrentDemand" => "車端依雙方上限提出電壓和電流需求。樁端回報的輸出值會與虛擬電表比對。",
        "WeldingDetection" => "虛擬接觸器開啟後，車端確認樁端回報的電壓已下降。",
        "SessionStop" => "車端請求終止會話，樁端確認。雙方皆須完成結束程序才算通過。",
        "FIN" | "Closed" => "檢查兩端的終止狀態，釋放這次模擬使用的虛擬連線。",
        "Invalid" => "在設定的取樣時間，CP 電壓未達 B 狀態範圍，已停止後續通訊。",
        "A" => "CP 未連接。電源輸出維持關閉。",
        "B" => "連接但尚未就緒。5% PWM 代表可進行數位通訊。",
        "C" => "虛擬車端已就緒。此狀態本身不會開啟模擬輸出。",
        "LocalStop" | "CurrentZero" | "ContactorsOpened" | "PowerOff" => {
            "停止模擬電流並確認虛擬輸出關閉。"
        }
        "LockRequested" | "Locked" | "Unlocked" => {
            "接頭需先完成虛擬鎖定才能進入 C 狀態。模擬輸出關閉後才解除鎖定。"
        }
        "Sequence" => "車端尚未收到模擬機構的確認。等待時間到期，結束這次會話。",
        "Ongoing" => "等待中的階段已超時。車端結束這次會話，清除虛擬輸出。",
        "ClosureRequested" => "預充完成。車端等待模型確認接觸器已經閉合。",
        "TargetReached" => {
            "車端在首次收到達標回報時停充。一般模型用電量積分，pyPLC 示範模式用時間推算電量百分比。"
        }
        "ContactorsClosed" => "只有在模型確認授權、電纜檢查及預充成功後，才會閉合虛擬接觸器。",
        "FailClosed" | "Abort" | "PeerClosed" | "NoLink" | "LinkStalled" | "Response" => {
            "通訊或授權未完成。模擬器會結束這次嘗試並清除虛擬輸出。"
        }
        "SdpRetry" => "第一次探索沒有回應。虛擬計時器到期後，車端會再次嘗試。",
        "NetworkSummary" => "計入虛擬網路內的傳輸與確認封包。這個數字比應用層訊息數大。",
        _ => "此項由離線模擬器記錄。",
    }
}
pub fn detail(run: &Run, i: usize) -> String {
    let r = &run.rows[i];
    let direction = match r.from {
        "EVCC" => "EVCC → SECC",
        "SECC" => "SECC → EVCC",
        _ => "本機事件",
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
                "<span class=sample>第 {} 輪 · SOC {}% · 累積 {:.3} Wh</span>",
                index + 1,
                s.soc_percent,
                s.energy_mwh as f64 / 1000.
            )
            .unwrap();
        }
    }
    let states = if let Some(state) = r.state.and_then(|ix| run.states.get(ix)) {
        format!(
            r#"<div class="states"><span>送出時的狀態</span><div><b>EVCC</b> {}</div><div><b>SECC</b> {}</div></div>"#,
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
            return format!("<p class=empty>車端未收到第一筆電流回覆，無法繪圖。</p><p class=empty>等待期間，虛擬電源累積了 <b>{:.3} Wh</b>。此值由樁端模型計算。</p>",r.total_mwh as f64/1000.);
        }
        return "<p class=empty>本次模擬在電流迴圈前結束。</p>".into();
    }
    let last = r.samples.last().unwrap();
    let top = r.samples.iter().map(|s| s.milliamps).max().unwrap();
    let energy = if last.energy_mwh >= 1_000_000 {
        format!("{:.3} kWh", last.energy_mwh as f64 / 1_000_000.)
    } else {
        format!("{:.3} Wh", last.energy_mwh as f64 / 1000.)
    };
    let mut html = format!(
        r#"<div class="numbers"><span>回報電壓<b>{:.0} V</b></span><span>峰值電流<b>{:.0} A</b></span><span>最後累積電量<b>{energy}</b></span></div>"#,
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
        write!(html,r##"<svg viewBox="0 0 360 142" role="img" aria-label="模擬電池電量隨時間從百分之四十增加到百分之八十">
        <g stroke="#d2ddea" fill="none"><path d="M38 15H348M38 65H348M38 115H348" stroke-dasharray="3 4"/></g>
        <text y="19">80%</text><text y="69">60%</text><text y="119">40%</text>
        <path fill="#e3f5ef" d="{steps}V115Z"/><path d="{steps}" stroke="#087660" stroke-width="2" fill="none"/>
        <line id="marker" x1="0" x2="0" y1="12" y2="115" stroke="#2351c2" stroke-width="2"/>
        <text x="38" y="137">0 分</text><text x="348" y="137" text-anchor="end">{} 分 {} 秒</text></svg>
        <p>電池模型 40 kWh · SOC 40% → 80%</p>
        <p>綠線顯示各輪回覆時的整數電量。藍線標示所選事件，位置隨左側時序移動。</p>"##,seconds/60,seconds%60).unwrap();
        return html;
    }
    html.push_str(r##"<svg viewBox="0 0 360 142" role="img" aria-label="每輪回報電流，縱軸單位為安培"><g stroke="#d2ddea" fill="none"><path d="M32 15H350M32 65H350M32 115H350" stroke-dasharray="3 4"/></g><text x="1" y="19">50 A</text><text x="1" y="69">25 A</text><text x="1" y="119">0 A</text>"##);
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
        format!(r#"<text x="350" y="137" text-anchor="end">第 {count} 輪</text>"#)
    } else {
        String::new()
    };
    let start = r.config.equipment.soc_pct();
    write!(html,r##"<path d="{path}" stroke="#087660" stroke-width="2.5" fill="none"/>{dots}<text x="32" y="137">第 1 輪</text>{end}</svg><p>電池模型 40 kWh · SOC {start}% → {}%</p><p>各輪電流取自 CurrentDemand 回覆。電量依模擬時間積分，SOC 回報取整數。</p>"##,last.soc_percent).unwrap();
    html
}
pub fn checks(r: &Run) -> String {
    let mut h = String::new();
    for (k, v) in [
        ("協定", r.config.standard.name().into()),
        ("測試情境", title(r.config.scenario).into()),
        (
            "車端與樁端電流上限",
            format!(
                "{} A / {} A",
                r.config.equipment.vehicle_a, r.config.equipment.station_a
            ),
        ),
        ("EVCC", r.evcc_end.clone()),
        ("SECC", r.secc_end.clone()),
        ("串流讀取次數", r.stream_reads.to_string()),
        (
            "電源模型累積電量",
            format!("{:.3} Wh", r.total_mwh as f64 / 1000.),
        ),
        (
            "交叉解碼",
            format!("{} / {} 筆", r.independent_decodes, r.v2g_frames),
        ),
        (
            "虛擬電源",
            if r.power_off {
                "已關閉"
            } else {
                "未關閉"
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
    h.push_str("<p>使用 EIM 外部授權模型。離線執行 SLAC、IPv6、UDP、TCP 與 EXI，不含真實 PLC 載波、TLS 或硬體驗證。交叉解碼計算第二套 Rust 解碼器核對的 SAP 與 ISO 15118-2 訊息。</p>");
    h
}
