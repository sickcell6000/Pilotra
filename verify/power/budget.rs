//! Offline sensitivity budget. These rows combine different experiments and
//! do not represent a joint transient solve or a measured CM4 input waveform.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;
type Map = BTreeMap<&'static str, &'static str>;
fn table(s: &'static str) -> Vec<Map> {
    let mut lines = s.lines();
    let h = lines.next().unwrap().split(',').collect::<Vec<_>>();
    lines
        .map(|l| {
            assert!(!l.contains('"'));
            let v = l.split(',').collect::<Vec<_>>();
            assert_eq!(v.len(), h.len());
            let row: Map = h.iter().copied().zip(v).collect();
            assert_eq!(row.len(), h.len());
            row
        })
        .collect()
}
fn num(row: &Map, key: &str) -> f64 {
    let v = row[key].parse::<f64>().unwrap();
    assert!(v.is_finite());
    v
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.000001
}
fn unique(rows: &[Map], f: impl Fn(&Map) -> bool) -> &Map {
    let mut k = rows.iter().filter(|x| f(x));
    let v = k.next().unwrap();
    assert!(k.next().is_none());
    v
}
fn room(v: f64, up: bool) -> f64 {
    1000. * if up { v - 4.75 } else { 5.25 - v }
}
fn generate() -> String {
    let steps = table(include_str!(
        "../../reports/parity/verification/power/capacitor-steps.csv"
    ));
    let cases = table(include_str!(
        "../../reports/parity/verification/regulator/cases.csv"
    ));
    let endpoint = table(include_str!(
        "../../reports/parity/verification/contacts/endpoints.csv"
    ));
    assert_eq!((steps.len(), cases.len(), endpoint.len()), (72, 18, 72));
    let mut data=String::from("id,board,edge,initial_A,final_A,contact_mohm,old_initial_room_mV,old_final_room_mV,new_final_room_mV,excursion_mV,old_initial_less_excursion_mV,new_final_less_excursion_mV,final_peak_5V_mA,final_peak_return_mA,conditional_5V_contact_screen,conditional_voltage_screen\n");
    let mut keys = BTreeSet::new();
    for s in &steps {
        let board = s["role"];
        let a = num(s, "initial_A");
        let b = num(s, "final_A");
        let up = b > a;
        let edge = if up { "low" } else { "high" };
        let c = unique(&cases, |c| {
            near(num(c, "output_uF"), num(s, "assumed_output_uF"))
                && near(num(c, "output_ESR_mohm"), num(s, "assumed_ESR_mohm"))
                && near(num(c, "hi_A"), a.max(b))
                && near(num(c, "lo_A"), a.min(b))
        });
        assert!(near(num(c, "source_V"), 9.));
        let excursion = num(c, if up { "drop_mV" } else { "rise_mV" });
        let old = num(s, "headroom_mV");
        for r in ["0", "10", "20", "30", "60", "90"] {
            let pt = |load| {
                unique(&endpoint, |x| {
                    x["board"] == board
                        && x["edge"] == edge
                        && near(num(x, "load_A"), load)
                        && x["contact_mohm"] == r
                })
            };
            let pre = pt(a);
            let end = pt(b);
            assert!((old - room(num(pre, "old_5V_at_host_V"), up)).abs() <= 0.000051);
            let ideal = room(num(end, "old_5V_at_host_V"), up);
            let adj = room(num(end, "new_5V_at_host_V"), up);
            let peak = num(end, "peak_5V_mA");
            let ret = num(end, "peak_return_mA");
            let id = c["id"];
            assert!(keys.insert((id, board, edge, r)));
            writeln!(data,"{id},{board},{edge},{a},{b},{r},{old:.4},{ideal:.6},{adj:.6},{excursion:.6},{:.6},{:.6},{peak:.6},{ret:.6},{},{}",old-excursion,adj-excursion,peak<=300.,adj>=excursion).unwrap();
        }
    }
    assert_eq!(keys.len(), 432);
    data
}
fn main() {
    let out = std::env::args_os().nth(1).expect("new CSV path");
    let text = generate();
    std::fs::File::create_new(out)
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn margins_have_opposite_polarity() {
        assert!(near(room(4.8, true), 50.) && near(room(5.15, false), 100.));
    }
    #[test]
    fn joins_require_exactly_one_match() {
        assert_eq!(generate().lines().count(), 433);
    }
    #[test]
    #[should_panic]
    fn repeated_key_rejected() {
        let rows = table("id\nx\nx\n");
        unique(&rows, |_| true);
    }
}
