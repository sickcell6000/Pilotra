//! Fixed application processing schedules. Only a simulated clock is changed.
//! These waits model host work. They are not measured PLC or TCP delays.
use super::{checked_simulation, Config, Run, Scenario, Standard};
use anyhow::Result;
use serde::Serialize;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Schedule {
    Fast,
    #[default]
    Regular,
    Moderate,
    Busy,
    Variable,
}
impl Schedule {
    pub const ALL: [Self; 5] = [
        Self::Fast,
        Self::Regular,
        Self::Moderate,
        Self::Busy,
        Self::Variable,
    ];
    pub(super) fn cost(self, idx: usize) -> (u64, u64) {
        match self {
            Self::Fast => (1, 1),
            Self::Regular => (3, 3),
            Self::Moderate => (7, 7),
            Self::Busy => (19, 17),
            Self::Variable => [(8, 12), (1, 4), (13, 12), (4, 3), (5, 16), (20, 18)][idx % 6],
        }
    }
}

/// Runs one of the compiled pairs without any external clock, connection or peer.
pub fn scheduled_pair(standard: Standard, scenario: Scenario, schedule: Schedule) -> Result<Run> {
    checked_simulation(Config::for_case(standard, scenario), None, None, schedule)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Outcome;
    #[test]
    #[ignore = "complete SOC sweeps, including both long runs"]
    fn full_charge_under_each_host_schedule() {
        for profile in Standard::ALL {
            for schedule in Schedule::ALL {
                let r = scheduled_pair(profile, Scenario::Full, schedule)
                    .unwrap_or_else(|e| panic!("{profile:?}/{schedule:?}: {e:#}"));
                assert_eq!(r.outcome, Outcome::Completed);
                let last = r.samples.last().unwrap();
                assert_eq!(last.soc_percent, 80);
                assert!((16_000_000..=16_000_700).contains(&r.total_mwh));
                assert_eq!(last.energy_mwh, r.total_mwh);
                assert_eq!(r.ledger.requests.len(), r.samples.len());
                println!(
                    "long,{profile:?},{schedule:?},{},{},{},{}",
                    r.samples.len(),
                    r.total_mwh,
                    r.elapsed_ms,
                    r.v2g_frames
                );
            }
        }
    }
    #[test]
    fn intermediate_voltage_is_not_the_final_sample() {
        for standard in Standard::ALL {
            let r = scheduled_pair(standard, Scenario::Demo, Schedule::Moderate).unwrap();
            let volts = r
                .rows
                .iter()
                .filter(|x| x.name == "PreChargeRes")
                .map(|x| x.info.as_str())
                .collect::<Vec<_>>();
            assert_eq!(volts, ["Ok / 0.0 V", "Ok / 214.0 V", "Ok / 230.0 V"]);
            let last = r
                .rows
                .iter()
                .rposition(|x| x.name == "PreChargeRes")
                .unwrap();
            let closure = r
                .rows
                .iter()
                .position(|x| x.name == "ClosureRequested")
                .unwrap();
            assert!(closure > last);
        }
    }
    #[test]
    fn all_short_runs_are_invariant_in_outcome_across_processing_schedules() {
        for standard in Standard::ALL {
            for scenario in Scenario::QUICK {
                let original = scheduled_pair(standard, scenario, Schedule::Regular).unwrap();
                for schedule in Schedule::ALL
                    .into_iter()
                    .filter(|s| *s != Schedule::Regular)
                {
                    let r = scheduled_pair(standard, scenario, schedule).unwrap_or_else(|e| {
                        panic!("{standard:?}/{scenario:?}/{schedule:?}: {e:#}")
                    });
                    assert_eq!(r.outcome, original.outcome);
                    if scenario == Scenario::Normal {
                        for (i, m) in r.samples.iter().enumerate().skip(1) {
                            if !matches!(schedule, Schedule::Variable) {
                                let both = schedule.cost(i);
                                assert_eq!(m.ms - r.samples[i - 1].ms, 100 + both.0 + both.1);
                            }
                        }
                    }
                    if original.outcome == Outcome::Completed && scenario.until_target() {
                        assert!(r.samples.last().unwrap().soc_percent >= scenario.goal());
                    }
                }
            }
        }
    }
}
