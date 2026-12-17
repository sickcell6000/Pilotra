//! Summarize a closed delivery_full test log. Reads only test stdout from
//! standard input. Does not consume frames or talk to a controller.
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, BufRead},
};

const BASE: &str = include_str!("../tests/vectors/pacing-b94eac9.csv");
type Group = (String, String, String, u64, u64);
#[derive(Default)]
struct Total {
    matrix: BTreeSet<(u64, u64, u64, u64)>,
    normal: u64,
    delayed_c: u64,
    delayed_b: u64,
    total_delay_c: u64,
    total_delay_b: u64,
    old_rejection: u64,
    turns: u64,
    docs: u64,
    least: Option<u64>,
    most: u64,
}
fn main() {
    let mut baseline = BTreeMap::new();
    for s in BASE.lines().skip(1) {
        let row: Vec<_> = s.split(',').collect();
        assert_eq!(row.len(), 19);
        let key = (
            row[2],
            row[0].parse::<u64>().unwrap(),
            row[1].parse::<u64>().unwrap(),
        );
        assert!(baseline.insert(key, row).is_none());
    }
    assert_eq!(baseline.len(), 1584);
    let mut groups: BTreeMap<Group, Total> = BTreeMap::new();
    let mut count = 0;
    let mut complete = false;
    for line in io::stdin().lock().lines() {
        let s = line.unwrap();
        if s.starts_with("test result: ok.") {
            complete = true;
        }
        if !s.starts_with("HOST,") {
            continue;
        }
        let a: Vec<_> = s.split(',').collect();
        assert_eq!(a.len(), 20);
        let n = |k: usize| a[k].parse::<u64>().unwrap();
        assert!(matches!(a[1], "din" | "iso2"));
        let (go, back) = (n(4), n(5));
        assert!((1..=12).contains(&go) && (1..=12).contains(&back));
        let range = match a[3] {
            "C_fixed" => 2..=5,
            "C_new_lock" => 7..=9,
            _ => panic!("invalid observation group"),
        };
        let (ec, sc, eb, sb) = (n(6), n(7), n(8), n(9));
        assert!(range.contains(&ec) && range.contains(&sc));
        assert!((1..=3).contains(&eb) && (1..=3).contains(&sb));
        let reference = &baseline[&(a[2], go, back)];
        let done = matches!(reference[17], "UserRequested" | "AccuFull");
        assert_eq!(a[17], reference[17]);
        assert_eq!(a[16], done.to_string());
        assert_eq!((a[14], a[15]), (reference[3], reference[14]));
        let c_wait = sc.saturating_sub(ec + go) * 30;
        let b_wait = if done {
            sb.saturating_sub(eb + go) * 30
        } else {
            0
        };
        let change = (ec - 1) * 30 + if done { eb * 30 + b_wait } else { 0 };
        assert_eq!((n(10), n(11), n(12)), (c_wait, b_wait, change));
        assert_eq!(n(13), reference[6].parse::<u64>().unwrap() + change);
        assert_eq!(n(18), u64::from(b_wait != 0));
        assert_eq!(a[19], "NOT_VERIFIED");
        let t = groups
            .entry((a[1].into(), a[2].into(), a[3].into(), go, back))
            .or_default();
        assert!(t.matrix.insert((ec, sc, eb, sb)), "duplicate combination");
        t.normal += u64::from(done);
        t.delayed_c += u64::from(c_wait != 0);
        t.delayed_b += u64::from(b_wait != 0);
        t.total_delay_c += c_wait;
        t.total_delay_b += b_wait;
        t.old_rejection += n(18);
        t.turns += n(14);
        t.docs += n(15);
        t.least = Some(t.least.map_or(change, |v| v.min(change)));
        t.most = t.most.max(change);
        count += 1;
    }
    assert!(complete);
    assert_eq!(count, 518400);
    assert_eq!(groups.len(), 4608);
    for ((_, _, kind, _, _), t) in &groups {
        assert_eq!(t.matrix.len(), if kind == "C_fixed" { 144 } else { 81 });
    }
    println!("profile,case,observation,request_ticks,response_ticks,sessions,normal_end,station_wait_c,station_wait_b,sum_station_c_ms,sum_station_b_ms,vehicle_only_rejections,turns,documents,min_added_ms,max_added_ms,physical_release");
    for ((standard, ex, kind, go, back), t) in groups {
        println!(
            "{standard},{ex},{kind},{go},{back},{},{},{},{},{},{},{},{},{},{},{},NOT_VERIFIED",
            t.matrix.len(),
            t.normal,
            t.delayed_c,
            t.delayed_b,
            t.total_delay_c,
            t.total_delay_b,
            t.old_rejection,
            t.turns,
            t.docs,
            t.least.unwrap(),
            t.most
        );
    }
}
