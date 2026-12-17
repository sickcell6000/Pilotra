//! Fixed, local regression suite. The only argument is a fresh output directory.
//! No external packet, endpoint, identity, driver, clock or configuration inputs.
use anyhow::{ensure, Context, Result};
use pilot_b1_model::bench::{
    fixtures::{fixture_crosscheck, power_crosscheck, FixtureEnd},
    report::{csv_text, title},
    scheduled_pair, simulate,
    upstream::{self, Correspondence, Example},
    Config, Equipment, Run, Scenario, Schedule, Standard,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[path = "normal_check/readback.rs"]
mod readback;

const SOURCE: &str = "b94eac949cf80cbb359a5b02eb33b30b16479c9e";
const TEMPLATE: &str = include_str!("../../view/normal.html");

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let folder = match args.next() {
        Some(s) => PathBuf::from(s),
        None => PathBuf::from(format!(
            "pilot-normal-{}",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs()
        )),
    };
    ensure!(
        args.next().is_none(),
        "usage: normal-check [new-output-directory]"
    );
    fs::create_dir(&folder)
        .context("supply a new output directory inside an existing directory")?;
    println!("Pilot B1  |  Offline EVCC + SECC  |  No connected devices");
    println!("Calculating both DC profiles and five virtual processing schedules ...");
    let mut suite = Suite::default();
    suite.reference()?;
    suite.catalogue()?;
    println!("Checking equipment, new pairs and low-voltage model inputs ...");
    suite.equipment()?;
    suite.reinitialize()?;
    suite.fixtures()?;
    suite.finish(&folder)?;
    println!(
        "PASS. Report in {}. Offline pairs only. Prototype release remains on hold.",
        folder.display()
    );
    Ok(())
}

#[derive(Default)]
struct Suite {
    exports: BTreeMap<&'static str, String>,
    summaries: Vec<Value>,
    inputs: BTreeMap<String, Vec<usize>>,
    timings: Vec<Value>,
    refs: Vec<Value>,
    comparisons: Vec<Value>,
    counts: BTreeMap<&'static str, usize>,
}

fn cells(r: &Run, name: &str) -> usize {
    r.rows.iter().filter(|x| x.name == name).count()
}
fn signature(r: &Run) -> Result<String> {
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, r)?;
    Ok(format!("{:x}", hash.finalize()))
}
fn reason(r: &Run) -> &'static str {
    use Scenario::*;
    match r.config.scenario {
        StationStop => "Charger side requested stop",
        Demo => "Demo battery reached 98%",
        Full | TargetSoc | Taper => "Integrated energy reached 80%",
        Normal | Custom | Limited | SdpRetry | Immediate | Patient | Feedback | Derating | Ramp => {
            "EV side requested stop"
        }
        LockTimeout => "No lock confirmation",
        AuthTimeout => "External authorization timeout",
        ParameterTimeout => "Supply parameter timeout",
        CableTimeout => "Cable check timeout",
        CableRejected => "Cable check not passed",
        PrechargeTimeout => "Precharge not ready",
        ContactorTimeout => "No closure feedback",
        NoCommon => "Protocol selection failed",
        Denied => "External authorization denied",
        Timeout => "Current response wait timeout",
        Unplug => "Control Pilot interrupted",
        HeavyCp => "Pilot check failed",
        NoLink => "Pairing not completed",
    }
}

// Direction, counts and time ranges only. No payloads, addresses or IDs.
fn timeline(r: &Run) -> Vec<Value> {
    let mut rows = Vec::new();
    let mut previous = "";
    let mut first = 0;
    let mut count = 0;
    let mut replies = 0;
    let mut last = 0;
    let mut states = None;
    for (i, t) in r.rows.iter().enumerate() {
        let label = match t.layer {
            "CP" => match t.name.as_str() {
                "A" if i == 0 => "Standby",
                "A" => "Back to standby",
                "B" => "CP B",
                "C" => "CP C",
                _ => "CP condition not met",
            },
            "SLAC" => "SLAC",
            "SDP" | "UDP" => "SDP",
            "TCP" => match t.name.as_str() {
                "Established" => "TCP connect",
                "FIN" => "TCP close",
                "Abort" => "Connection aborted",
                _ => continue,
            },
            "SAP" => "Protocol negotiation",
            "V2G" => match t.name.trim_end_matches("Req").trim_end_matches("Res") {
                "SessionSetup" => "Session setup",
                "ServiceDiscovery" => "Service discovery",
                "ServicePaymentSelection" | "PaymentServiceSelection" => "External payment selection",
                "ContractAuthentication" | "Authorization" => "External authorization",
                "ChargeParameterDiscovery" => "Charge parameters",
                "CableCheck" => "Cable check",
                "PreCharge" => "Precharge",
                "PowerDelivery"
                    if t.info == "Start" || (t.name.ends_with("Res") && previous == "Start power delivery") =>
                {
                    "Start power delivery"
                }
                "PowerDelivery" => "Stop power delivery",
                "CurrentDemand" => "Current demand",
                "WeldingDetection" => "Welding detection",
                "SessionStop" => "Session stop",
                _ => continue,
            },
            _ => match t.name.as_str() {
                "Locked" => "Lock confirmed",
                "ContactorsClosed" => "Closure confirmed",
                "CurrentZero" => "Current at zero",
                "ContactorsOpened" => "Opening confirmed",
                "Unlocked" => "Unlock",
                "FailClosed" => "Supervisor shutdown",
                "PowerOff" => "Output off",
                "LinkStalled" => "Response not delivered",
                "LocalStop" | "TargetReached" => reason(r),
                "SECCDiscoveryReq" | "SECCDiscoveryRes" | "SdpRetry" => "SDP",
                _ => continue,
            },
        };
        if label != previous {
            if !previous.is_empty() {
                rows.push(json!([previous, first, last, count, replies, states]))
            }
            first = t.ms;
            previous = label;
            count = 0;
            replies = 0;
            states = None;
        }
        last = t.ms;
        if t.from == "EVCC" {
            count += 1
        }
        if t.from == "SECC" {
            replies += 1
        }
        if t.state.is_some() {
            states = t.state;
        }
    }
    if !previous.is_empty() {
        rows.push(json!([previous, first, last, count, replies, states]))
    }
    rows
}

fn readings(r: &Run) -> Vec<Value> {
    (0..r.samples.len())
        .map(|i| {
            let a = &r.ledger.requests[i];
            let b = &r.ledger.replies[i];
            let m = &r.samples[i];
            json!([
                i + 1,
                m.ms,
                a.target_ma,
                b.present_ma,
                b.limit_ma,
                m.energy_mwh,
                m.soc_percent,
                m.millivolts
            ])
        })
        .collect()
}

impl Suite {
    fn reference(&mut self) -> Result<()> {
        self.counts
            .insert("source_turns", upstream::verify_decisions()?);
        let mut file=String::from("example,turn,stage,request_ms,reply_ms,processed_ms,decision,reported_half_pct,target_dV,target_dA,reported_dV,reported_dA\n");
        let mut checks =
            String::from("example,profile,pair_case,source_stop,pair_stop,stage_comparison\n");
        let blank = |x: Option<u16>| x.map(|v| v.to_string()).unwrap_or_default();
        for example in Example::ALL {
            let r = upstream::reference(example)?;
            ensure!(r.released);
            for (i, t) in r.turns.iter().enumerate() {
                writeln!(
                    file,
                    "{example:?},{},{:?},{},{},{},{:?},{},{},{},{},{}",
                    i + 1,
                    t.stage,
                    t.request_ms,
                    t.reply_ms,
                    t.processed_ms,
                    t.decision,
                    blank(t.publication.map(u16::from)),
                    blank(t.requested_dv),
                    blank(t.requested_da),
                    blank(t.indicated_dv),
                    blank(t.indicated_da)
                )?;
            }
            self.refs.push(json!({
                "example":example,"visits":r.votes,"actions":r.actions,"end":r.reason,"duration":r.elapsed_ms,
                "session_stop":r.session_stop_completed,"released":r.released,
                "at_decision":r.soc_at_stop_half_pct,"final_soc":r.final_half_pct,
                "precharge":r.turns.iter().filter(|t|t.stage==upstream::Stage::Precharge).map(|t|json!([t.processed_ms,t.indicated_dv])).collect::<Vec<_>>()
            }));
            if let Some(s) = example.peer_test() {
                for p in Standard::ALL {
                    let peer = simulate(Config::for_case(p, s))?;
                    let check = upstream::compare_stages(&r, &peer)?;
                    let key = if check == Correspondence::SameStages {
                        "same_stages"
                    } else {
                        "different_stages"
                    };
                    *self.counts.entry(key).or_default() += 1;
                    self.comparisons
                        .push(json!([example, p.slug(), s.slug(), check]));
                    writeln!(
                        checks,
                        "{example:?},{},{},{},{},{check:?}",
                        p.slug(),
                        s.slug(),
                        r.session_stop_completed,
                        cells(&peer, "SessionStopRes") == 1
                    )?;
                }
            }
        }
        self.exports.insert("source-turns.csv", file);
        self.exports.insert("stage-comparison.csv", checks);
        Ok(())
    }

    fn catalogue(&mut self) -> Result<()> {
        let mut file=String::from("profile,case,application_outcome,elapsed_ms,application_messages,second_rust_decodes,receive_chunks,current_responses,mWh,evcc_end,secc_end,power_off,last_pilot,run_sha256\n");
        let mut timing=String::from("profile,case,schedule,application_outcome,elapsed_ms,application_messages,current_responses,mWh,precharge_replies,power_off,run_sha256\n");
        let mut trace=String::from("profile,case,index,asked_ms,received_ms,requested_mA,actual_mA,station_max_mA,actual_mV,SOC,mWh\n");
        for p in Standard::ALL {
            for s in Scenario::all() {
                let mut observed = None;
                for schedule in Schedule::ALL {
                    let r = scheduled_pair(p, s, schedule)?;
                    ensure!(r.power_off && r.pilot_final == "A");
                    ensure!(observed.is_none_or(|o| o == r.outcome));
                    observed = Some(r.outcome);
                    *self.counts.entry("all_exi").or_default() += r.v2g_frames;
                    *self.counts.entry("all_readings").or_default() += r.samples.len();
                    let k = signature(&r)?;
                    let loops = r.samples.len();
                    let p_id = p.slug();
                    let name = s.slug();
                    writeln!(
                        timing,
                        "{p_id},{name},{schedule:?},{},{},{},{loops},{},{},{},{k}",
                        r.outcome,
                        r.elapsed_ms,
                        r.v2g_frames,
                        r.total_mwh,
                        cells(&r, "PreChargeRes"),
                        r.power_off
                    )?;
                    self.timings.push(json!([
                        p_id,
                        name,
                        schedule,
                        r.outcome,
                        r.elapsed_ms,
                        r.v2g_frames,
                        loops,
                        r.total_mwh,
                        cells(&r, "PreChargeRes")
                    ]));
                    if schedule != Schedule::Regular {
                        continue;
                    }
                    *self.counts.entry("exi").or_default() += r.v2g_frames;
                    *self.counts.entry("peer_decodes").or_default() += r.independent_decodes;
                    *self
                        .counts
                        .entry(if r.outcome == pilot_b1_model::bench::Outcome::Completed {
                            "completed"
                        } else {
                            "controlled_ends"
                        })
                        .or_default() += 1;
                    writeln!(
                        file,
                        "{p_id},{name},{},{},{},{},{},{loops},{},{},{},{},{},{k}",
                        r.outcome,
                        r.elapsed_ms,
                        r.v2g_frames,
                        r.independent_decodes,
                        r.stream_reads,
                        r.total_mwh,
                        csv_text(&r.evcc_end),
                        csv_text(&r.secc_end),
                        r.power_off,
                        r.pilot_final
                    )?;
                    for (i, m) in r.samples.iter().enumerate() {
                        let a = &r.ledger.requests[i];
                        let b = &r.ledger.replies[i];
                        writeln!(
                            trace,
                            "{p_id},{name},{},{},{},{},{},{},{},{},{}",
                            i + 1,
                            a.ms,
                            b.ms,
                            a.target_ma,
                            b.present_ma,
                            b.limit_ma,
                            b.present_mv,
                            m.soc_percent,
                            m.energy_mwh
                        )?;
                    }
                    self.summaries.push(json!({
                        "profile":p_id,"case":name,"title":title(s),"reason":reason(&r),
                        "outcome":r.outcome,"ms":r.elapsed_ms,"messages":r.v2g_frames,"loops":loops,
                        "total":r.total_mwh,"second":r.independent_decodes,"off":r.power_off,"pilot":r.pilot_final,
                        "session_stop":cells(&r,"SessionStopRes")==1,"evcc":r.evcc_end,"secc":r.secc_end,
                        "selected":r.ledger.external_payment,"plan":r.ledger.plan,"offer":r.ledger.station_max_ma,
                        "precharge":cells(&r,"PreChargeRes"),"sdp":cells(&r,"SECCDiscoveryReq"),
                        "samples":readings(&r),"timeline":timeline(&r),"states":r.states,
                        "circuit":r.circuit,"residual":r.ledger.residual_mv,
                    }));
                }
            }
            println!("{} completed all processing schedules.", p.name());
        }
        self.exports.insert("sessions.csv", file);
        self.exports.insert("schedules.csv", timing);
        self.exports.insert("meter.csv", trace);
        Ok(())
    }

    fn equipment(&mut self) -> Result<()> {
        let mut file=String::from("profile,pack_V,vehicle_A,station_A,initial_SOC,chunk_size,last_mA,samples,mWh,complete\n");
        for standard in Standard::ALL {
            for pack_v in [300, 345, 390] {
                for vehicle_a in [5, 32, 50] {
                    for station_a in [5, 30, 60] {
                        for soc in [5, 40, 75] {
                            let mut prior = None;
                            for chunk in [1, 7, 16384] {
                                let equipment = Equipment {
                                    pack_v,
                                    vehicle_a,
                                    station_a,
                                    initial_wh: soc * 400,
                                };
                                let r = simulate(Config {
                                    equipment,
                                    chunk,
                                    cycles: 5,
                                    ..Config::for_case(standard, Scenario::Custom)
                                })?;
                                let ma = r.samples.last().context("no samples")?.milliamps;
                                ensure!(ma == 1000 * i64::from(vehicle_a.min(station_a)));
                                ensure!(r.outcome == pilot_b1_model::bench::Outcome::Completed);
                                ensure!(prior.is_none_or(|m| m == r.total_mwh));
                                prior = Some(r.total_mwh);
                                writeln!(file,"{},{pack_v},{vehicle_a},{station_a},{soc},{chunk},{ma},{},{},true",standard.slug(),r.samples.len(),r.total_mwh)?;
                            }
                        }
                    }
                }
            }
        }
        self.counts.insert("equipment", file.lines().count() - 1);
        self.exports.insert("equipment.csv", file);
        Ok(())
    }

    fn reinitialize(&mut self) -> Result<()> {
        let mut file=String::from("profile,previous_case,previous_power_off,previous_final_cp,fresh_terminal,fresh_mWh,same_as_cold_start\n");
        for p in Standard::ALL {
            let cold = signature(&simulate(Config::new(p))?)?;
            for s in Scenario::QUICK {
                let a = simulate(Config::for_case(p, s))?;
                ensure!(a.power_off && a.pilot_final == "A");
                let b = simulate(Config::new(p))?;
                ensure!(
                    cold == signature(&b)?,
                    "new simulated pair differs after {s:?}"
                );
                writeln!(
                    file,
                    "{},{},{},{},{},{},true",
                    p.slug(),
                    s.slug(),
                    a.power_off,
                    a.pilot_final,
                    b.outcome,
                    b.total_mwh
                )?;
            }
        }
        self.counts.insert("fresh_after", file.lines().count() - 1);
        self.exports.insert("new-pairs.csv", file);
        Ok(())
    }

    fn fixtures(&mut self) -> Result<()> {
        let mut pp=String::from("profile,cp_fixture,harness,pp_case,rail_mV,classification,disposition,application_messages,mWh\n");
        for row in fixture_crosscheck()? {
            let i = match row.end {
                FixtureEnd::NoPresence => 0,
                FixtureEnd::PilotBlocked => 1,
                FixtureEnd::StoppedNormally => 2,
            };
            let k = format!("{} / {}", row.standard.slug(), row.harness);
            self.inputs.entry(k).or_insert_with(|| vec![0; 3])[i] += 1;
            writeln!(
                pp,
                "{},{},{},{},{},{},{:?},{},{}",
                row.standard.slug(),
                row.circuit,
                row.harness,
                row.pp_case,
                row.rail_mv,
                row.classification,
                row.end,
                row.delivered_frames,
                row.total_mwh
            )?;
        }
        let mut power = String::from(
            "ev_source,se_source,ev_rail,se_rail,two_matching,two_rails_within,disposition\n",
        );
        for a in power_crosscheck()? {
            let decision = if !a.two_matches {
                "source_held"
            } else if !a.two_rails_within {
                "rail_held"
            } else {
                "budget_within"
            };
            *self.counts.entry(decision).or_default() += 1;
            writeln!(
                power,
                "{},{},{},{},{},{},{}",
                a.ev_source,
                a.se_source,
                a.ev_rail,
                a.se_rail,
                a.two_matches,
                a.two_rails_within,
                decision
            )?;
        }
        self.exports.insert("harness.csv", pp);
        self.exports.insert("power-screen.csv", power);
        Ok(())
    }

    fn finish(mut self, dir: &Path) -> Result<()> {
        ensure!(self.summaries.len() == 54 && self.timings.len() == 270);
        ensure!(self.counts["same_stages"] == 18 && self.counts["different_stages"] == 2);
        ensure!(self.counts["equipment"] == 486 && self.counts["fresh_after"] == 52);
        ensure!(
            self.counts["budget_within"] == 36
                && self.counts["source_held"] == 525
                && self.counts["rail_held"] == 64
        );
        ensure!(self.inputs.len() == 4);
        let case_totals = self
            .inputs
            .values()
            .fold([0; 3], |a, v| [a[0] + v[0], a[1] + v[1], a[2] + v[2]]);
        ensure!(case_totals == [720, 360, 360]);
        let agreement = pilot_b1_model::bench::negotiation::selections()?;
        let visits = pilot_b1_model::bench::connection::repeated_visits()?;
        ensure!(agreement.len() == 12 && agreement.iter().filter(|c| c.agreed).count() == 10);
        let mut choices = String::from("offer,available,decision\n");
        let names = |list: &[Standard]| list.iter().map(|s| s.slug()).collect::<Vec<_>>().join("+");
        for a in &agreement {
            writeln!(
                choices,
                "{},{},{}",
                names(&a.offered),
                names(&a.available),
                a.chosen.map_or("no-common", Standard::slug)
            )?;
        }
        self.exports.insert("protocols.csv", choices);
        // This pin identifies the table of per-run summaries examined alongside
        // the separate libcbv2g test. A new build never claims to run that C test.
        let baseline_matches = format!(
            "{:x}",
            Sha256::digest(self.exports["schedules.csv"].as_bytes())
        )
            == "002861ab14c93c41d4991dd1f72bb67c95155dc04b45526216cd761065dd6763";
        let model = json!({"schema":2,"baseline_summary_match":baseline_matches,"pyplc":SOURCE,"release":"HOLD","choices":agreement,"visits":visits,
            "sessions":self.summaries,"schedules":self.timings,"counts":self.counts,"inputs":self.inputs,
            "reference":self.refs,"comparison":self.comparisons,
        });
        let summary = serde_json::to_string(&model)?;
        self.exports.insert("results.json", summary.clone());
        ensure!(TEMPLATE.matches("__REPORT_DATA__").count() == 1);
        let html = TEMPLATE.replace(
            "__REPORT_DATA__",
            &summary.replace('<', "\\u003c").replace('&', "\\u0026"),
        );
        self.exports.insert("Pilot-Normal.html", html);
        let mut manifest = String::new();
        for (name, body) in self.exports {
            fs::write(dir.join(name), &body)?;
            writeln!(manifest, "{:x}  {name}", Sha256::digest(body.as_bytes()))?;
        }
        let verified = readback::verify(dir, &manifest)?;
        println!("Export check passed: 10 CSV tables and {verified} individual meter readings.");
        fs::write(dir.join("SHA256SUMS"), manifest)?;
        println!("SUMMARY {}", serde_json::to_string(&self.counts)?);
        Ok(())
    }
}
