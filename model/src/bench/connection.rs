//! Connection-level and repeat-visit model of connMgr and pyPlcWorker.
//! Accepts only the fixed local lab events below. This does not monitor a NIC.
use anyhow::{ensure, Result};
use serde::Serialize;
const PER_SEC: u16 = 33;
const LEVELS: [u8; 6] = [10, 15, 20, 50, 80, 100];

#[derive(Default)]
struct Manager {
    remaining: [u16; 6],
    current: u8,
    triggered: bool,
    starts: u16,
    ended: u16,
    history: Vec<u8>,
}
impl Manager {
    fn modems(&mut self, pair: bool) {
        self.remaining[0] = 5 * PER_SEC;
        if pair {
            self.remaining[2] = 10 * PER_SEC;
        }
    }
    fn matching(&mut self) {
        self.remaining[1] = 20 * PER_SEC;
    }
    fn discovery(&mut self) {
        self.remaining[3] = 5 * PER_SEC;
    }
    fn connected(&mut self) {
        self.remaining[4] = 10 * PER_SEC;
    }
    fn application(&mut self, precharge: bool) {
        self.remaining[5] = if precharge {
            31 * PER_SEC
        } else {
            10 * PER_SEC
        };
    }

    fn tick(&mut self) {
        // The source assumes Ethernet link present on each worker call.
        let mut level = 5;
        for (v, l) in self.remaining.iter_mut().zip(LEVELS) {
            *v = v.saturating_sub(1);
            if *v > 0 {
                level = l
            }
        }
        if self.current != level {
            if self.current == 100 {
                self.ended += 1;
            }
            self.history.push(level);
            self.current = level;
        }
        if !self.triggered && level == 50 {
            self.starts += 1;
            self.triggered = true
        } else if level < 50 {
            self.triggered = false
        }
    }
    fn wait(&mut self, n: u16) {
        for _ in 0..n {
            self.tick()
        }
    }
}

#[derive(Serialize, Debug)]
pub struct Visits {
    pub levels: Vec<u8>,
    pub starts: u16,
    pub exits: u16,
    pub final_level: u8,
}

/// Synthetic indications test the lifecycle independently of HLC response
/// timing. The two visits use the *same* manager, including its previous level.
pub fn repeated_visits() -> Result<Visits> {
    let mut m = Manager::default();
    m.tick();
    for visit in 1..=2 {
        m.modems(false);
        m.tick();
        m.matching();
        m.tick();
        m.modems(true);
        m.tick();
        for _ in 0..4 {
            m.discovery();
            m.tick();
        }
        ensure!(m.starts == visit);
        m.connected();
        m.tick();
        m.application(false);
        m.tick();
        m.application(true);
        m.wait(31 * PER_SEC - 1);
        ensure!(m.current == 100);
        m.tick();
        ensure!(m.current == 5 && m.ended == visit && !m.triggered);
    }
    Ok(Visits {
        levels: m.history,
        starts: m.starts,
        exits: m.ended,
        final_level: m.current,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precharge_hold_observed_once_per_visit() {
        let r = repeated_visits().unwrap();
        assert_eq!(
            r.levels,
            [5, 10, 15, 20, 50, 80, 100, 5, 10, 15, 20, 50, 80, 100, 5]
        );
        assert_eq!((r.starts, r.exits, r.final_level), (2, 2, 5));
    }
    #[test]
    fn each_report_expires_on_the_original_worker_tick() {
        for (duration, report) in [(5, 0), (20, 1), (10, 2), (5, 3), (10, 4), (10, 5), (31, 5)] {
            let mut m = Manager::default();
            match report {
                0 => m.modems(false),
                1 => m.matching(),
                2 => m.modems(true),
                3 => m.discovery(),
                4 => m.connected(),
                _ => m.application(duration == 31),
            }
            m.wait(duration * 33 - 1);
            assert_eq!(m.current, LEVELS[report]);
            m.tick();
            assert_eq!(m.current, 5);
        }
    }
    #[test]
    fn lower_status_indications_cannot_retrigger_a_busy_worker() {
        let mut m = Manager::default();
        m.discovery();
        m.tick();
        m.connected();
        m.tick();
        m.application(false);
        m.wait(310);
        assert_eq!(m.current, 100);
        m.discovery();
        m.wait(20);
        assert_eq!(m.current, 50);
        assert_eq!(m.starts, 1);
        m.wait(145);
        assert_eq!(m.current, 5);
        m.discovery();
        m.tick();
        assert_eq!(m.starts, 2);
    }
}
