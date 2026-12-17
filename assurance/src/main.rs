//! An offline review of evidence completeness. No hardware, network, protocol,
//! vehicle identifiers, billing records or control interfaces. The only inputs
//! are the three-valued examples compiled below. A finding is never permission.
use std::fmt::Write;
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Mark {
    Yes,
    Absent,
    No,
}
impl Mark {
    fn label(self) -> &'static str {
        match self {
            Self::Yes => "supported",
            Self::Absent => "missing",
            Self::No => "contradicted",
        }
    }
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Review {
    Insufficient,
    Contradiction,
    Consistent,
}
impl Review {
    fn index(self) -> usize {
        match self {
            Self::Insufficient => 0,
            Self::Contradiction => 1,
            Self::Consistent => 2,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Insufficient => "insufficient",
            Self::Contradiction => "conflict",
            Self::Consistent => "consistent",
        }
    }
}
#[derive(Debug, Copy, Clone)]
struct Topic {
    id: &'static str,
    items: [&'static str; 4],
}
const TOPICS: [Topic; 3] = [
    Topic {
        id: "AUTH",
        items: [
            "account_approved",
            "scope_current",
            "billing_agrees",
            "audit_record",
        ],
    },
    Topic {
        id: "PHYSICAL",
        items: [
            "independent_measurement",
            "valid_record",
            "physical_agreement",
            "direction_authorized",
        ],
    },
    Topic {
        id: "STOP",
        items: [
            "event_record",
            "stop_acknowledged",
            "independent_end_evidence",
            "final_record_agrees",
        ],
    },
];
fn evaluate(m: [Mark; 4]) -> Review {
    if m.contains(&Mark::No) {
        Review::Contradiction
    } else if m.contains(&Mark::Absent) {
        Review::Insufficient
    } else {
        Review::Consistent
    }
}
fn possible(mut n: usize) -> [Mark; 4] {
    std::array::from_fn(|_| {
        let m = [Mark::Absent, Mark::Yes, Mark::No][n % 3];
        n /= 3;
        m
    })
}
// The counts are per review topic. They are not observed failures, system
// tests, risk probabilities, or percentages of devices.
fn cases() -> String {
    let mut csv =
        String::from("topic,example,evidence_1,evidence_2,evidence_3,evidence_4,disposition\n");
    for t in TOPICS {
        let mut counts = [0u32; 3];
        for i in 0..81 {
            let marks = possible(i);
            let finding = evaluate(marks);
            counts[finding.index()] += 1;
            let fields = marks.map(Mark::label).join(",");
            writeln!(csv, "{},{i:02},{fields},{}", t.id, finding.label()).unwrap();
        }
        // Four ternary items produce 3^4 tuples. One all-supported tuple,
        // 2^4-1 incomplete tuples, and 3^4-2^4 conflicting tuples.
        assert_eq!(counts, [15, 65, 1]);
    }
    csv
}
fn main() {
    if std::env::args().len() != 1 {
        eprintln!("This review accepts no inputs.");
        std::process::exit(2)
    }
    for topic in TOPICS {
        eprintln!("{}  {}", topic.id, topic.items.join(" / "));
    }
    print!("{}", cases());
}
#[cfg(test)]
mod tests {
    use super::*;
    use Mark::*;
    use Review::*;
    #[test]
    fn distinct_tuples() {
        let data = cases();
        let rows = data.lines().skip(1).collect::<Vec<_>>();
        assert_eq!(rows.len(), 243);
        for t in TOPICS {
            let mut set = std::collections::BTreeSet::new();
            for q in rows.iter().filter(|s| s.starts_with(t.id)) {
                let cols = q.split(',').collect::<Vec<_>>();
                assert!(set.insert(cols[2..6].to_vec()));
            }
            assert_eq!(set.len(), 81);
        }
    }
    #[test]
    fn one_missing_item_is_not_enough() {
        for k in 0..4 {
            let mut m = [Yes; 4];
            m[k] = Absent;
            assert_eq!(evaluate(m), Insufficient)
        }
    }
    #[test]
    fn a_conflict_takes_precedence() {
        for k in 0..81 {
            let m = possible(k);
            let intended = if m.iter().any(|s| matches!(s, No)) {
                Contradiction
            } else if m.iter().all(|s| matches!(s, Yes)) {
                Consistent
            } else {
                Insufficient
            };
            assert_eq!(evaluate(m), intended);
        }
    }
    #[test]
    fn missing_everything_is_not_evidence() {
        assert_eq!(evaluate([Absent; 4]), Insufficient);
    }
    #[test]
    fn sign_off_is_not_in_the_vocabulary() {
        assert_eq!(evaluate([Yes; 4]), Consistent);
        for s in cases().lines().skip(1) {
            assert!(matches!(
                s.rsplit(',').next(),
                Some("consistent" | "insufficient" | "conflict")
            ));
        }
    }
    #[test]
    fn stop_acknowledgement_alone_is_insufficient() {
        assert_eq!(evaluate([Yes, Yes, Absent, Absent]), Insufficient);
        assert_eq!(evaluate([Yes, Yes, No, Yes]), Contradiction);
    }
    #[test]
    fn identity_does_not_supply_consent() {
        assert_eq!(evaluate([Absent, Yes, Yes, Yes]), Insufficient);
        assert_eq!(evaluate([No, Yes, Yes, Yes]), Contradiction);
    }
    #[test]
    fn no_physical_record_from_the_protocol() {
        assert_eq!(evaluate([Absent, Absent, Yes, Yes]), Insufficient);
        assert_eq!(evaluate([Yes, Yes, No, Absent]), Contradiction);
    }
}
