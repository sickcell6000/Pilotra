//! Sensitivity only. Offline frozen callback observations. No serial or I/O API.
//! Place an ideal 30-byte 8N1 transmission at the first simulated callback.
//! Sweep a separate assumed host scheduling delay in whole milliseconds.
use std::collections::BTreeMap;

const FIXED: &str = include_str!("../tests/vectors/phase-delay.csv");
const MOVING: &str = include_str!("../tests/vectors/lock-delay.csv");
const TICK_NS: u64 = 30_000_000;
const CALLBACK_NS: u64 = 3944;
const BITS: u64 = 30 * (1 + 8 + 1);
const BAUD: u64 = 115_200;

fn projected_ns(duration: u64, host_ms: u64) -> u64 {
    let wire = (BITS * 1_000_000_000).div_ceil(BAUD);
    duration.checked_sub(CALLBACK_NS).unwrap() + wire + host_ms * 1_000_000
}
fn main() {
    let mut groups = BTreeMap::<_, Vec<u64>>::new();
    for (moving, data) in [(false, FIXED), (true, MOVING)] {
        for row in data.lines().skip(1) {
            let v: Vec<_> = row.split(',').collect();
            let kind = match (moving, v[3]) {
                (false, "B_to_C") => "C_fixed",
                (true, "B_to_C") => "C_new_lock",
                (false, "C_to_B") => "B_return",
                _ => panic!("unexpected transition"),
            };
            let ns = v[7].parse::<u64>().unwrap();
            assert_eq!(ns.div_ceil(TICK_NS).to_string(), v[8]);
            let list = groups.entry((v[0], v[1], kind)).or_default();
            assert_eq!(list.len().to_string(), v[2]);
            list.push(ns);
        }
    }
    assert_eq!(groups.len(), 12);
    println!("harness,role,observation,extra_host_ms,inputs,earliest_ns,latest_ns,first_tick,last_tick,changed_tick,outside_measured_ticks");
    for ((name, role, kind), list) in groups {
        assert_eq!(list.len(), 50);
        let actual: Vec<_> = list.iter().map(|n| n.div_ceil(TICK_NS)).collect();
        for ms in 0..=30 {
            let times: Vec<_> = list.iter().map(|n| projected_ns(*n, ms)).collect();
            let early = *times.iter().min().unwrap();
            let late = *times.iter().max().unwrap();
            let ticks: Vec<_> = times.iter().map(|n| n.div_ceil(TICK_NS)).collect();
            let changes = ticks.iter().zip(&actual).filter(|(u, v)| u != v).count();
            let outside = ticks.iter().filter(|n| !actual.contains(n)).count();
            println!(
                "{name},{role},{kind},{ms},50,{early},{late},{},{},{changes},{outside}",
                early.div_ceil(TICK_NS),
                late.div_ceil(TICK_NS)
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replace_instead_of_adding_twice() {
        assert_eq!(projected_ns(CALLBACK_NS, 0), 2_604_167);
        assert_eq!(projected_ns(90_243_264, 0), 92_843_487);
    }
    #[test]
    fn first_tick_includes_exact_equality() {
        let x = TICK_NS - projected_ns(CALLBACK_NS, 0) + CALLBACK_NS;
        assert_eq!(projected_ns(x, 0).div_ceil(TICK_NS), 1);
        assert_eq!(projected_ns(x + 1, 0).div_ceil(TICK_NS), 2);
    }
}
