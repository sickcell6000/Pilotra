//! In-memory availability study. No executable image, filesystem, updater,
//! signing key, firmware, device path or service action. The records represent
//! two tiny synthetic manifests and two role-labelled inert data objects.
//! SHA-256 here checks torn writes and accidental damage only, not origin.
use anyhow::{ensure, Result};
use pilot_b1_sense::{Harness, Side};
use serde::Serialize;
use sha2::{Digest, Sha256};
const SIZE: usize = 96;
const DATA: usize = SIZE - 32;
type Bytes = [u8; SIZE];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Confirmed,
    Pending,
    Trying,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Marker {
    sequence: u8,
    state: State,
    active: usize,
    fallback: usize,
    role: Side,
}
fn role_code(role: Side) -> u8 {
    match role {
        Side::Evcc => 1,
        Side::Secc => 2,
    }
}
fn seal(data: &mut Bytes) {
    let hash = Sha256::digest(&data[..DATA]);
    data[DATA..].copy_from_slice(&hash);
}
fn intact(v: &Bytes) -> bool {
    Sha256::digest(&v[..DATA])[..] == v[DATA..]
}
impl Marker {
    fn pack(self) -> Bytes {
        let mut v = [0; SIZE];
        v[0..4].copy_from_slice(b"test");
        v[4] = self.sequence;
        v[5] = match self.state {
            State::Confirmed => 1,
            State::Pending => 2,
            State::Trying => 3,
        };
        v[6] = self.active as u8;
        v[7] = self.fallback as u8;
        v[8] = role_code(self.role);
        seal(&mut v);
        v
    }
    fn unpack(v: &Bytes, role: Side) -> Option<Self> {
        if !intact(v)
            || v[..4] != *b"test"
            || v[8] != role_code(role)
            || v[6] > 1
            || v[7] > 1
            || v[6] == v[7]
        {
            return None;
        }
        let state = match v[5] {
            1 => State::Confirmed,
            2 => State::Pending,
            3 => State::Trying,
            _ => return None,
        };
        Some(Self {
            sequence: v[4],
            state,
            active: v[6].into(),
            fallback: v[7].into(),
            role,
        })
    }
}
fn inert(role: Side, generation: u8) -> Bytes {
    let mut v = [generation; SIZE];
    v[0..8].copy_from_slice(b"fixture!");
    v[8] = role_code(role);
    seal(&mut v);
    v
}
#[derive(Clone, Copy)]
struct Store {
    data: [Bytes; 2],
    markers: [Bytes; 2],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
enum Restart {
    Previous,
    FirstTrial,
    Updated,
    Hold,
}
impl Store {
    fn fresh(role: Side, old: usize) -> Self {
        let mut s = Self {
            data: [[0; SIZE]; 2],
            markers: [[0; SIZE]; 2],
        };
        s.data[old] = inert(role, 1);
        s.markers[0] = Marker {
            role,
            sequence: 1,
            state: State::Confirmed,
            active: old,
            fallback: 1 - old,
        }
        .pack();
        s
    }
    fn latest(&self, role: Side) -> Option<Marker> {
        self.markers
            .iter()
            .filter_map(|v| Marker::unpack(v, role))
            .max_by_key(|v| v.sequence)
    }
    fn restart(&self, role: Side) -> Restart {
        use Restart::*;
        let Some(m) = self.latest(role) else {
            return Hold;
        };
        let (slot, trial) = match m.state {
            State::Confirmed => (m.active, false),
            State::Pending => {
                // A damaged marker could have contained a previous attempt.
                // Only start when the prior confirmed record is still intact.
                let prior = self
                    .markers
                    .iter()
                    .filter_map(|b| Marker::unpack(b, role))
                    .any(|v| {
                        v.state == State::Confirmed
                            && v.active == m.fallback
                            && v.sequence + 1 == m.sequence
                    });
                if prior && self.data[m.fallback] == inert(role, 1) {
                    (m.active, true)
                } else {
                    (m.fallback, false)
                }
            }
            // A recorded attempt that did not reach confirmation is never
            // retried blindly. Consider the previously verified fixture.
            State::Trying => (m.fallback, false),
        };
        let d = &self.data[slot];
        if d == &inert(role, 1) {
            return Previous;
        }
        if d == &inert(role, 2) {
            return if trial { FirstTrial } else { Updated };
        }
        if self.data[m.fallback] == inert(role, 1) {
            Previous
        } else {
            Hold
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct PowerCut {
    pub role: &'static str,
    pub direction: &'static str,
    pub operation: &'static str,
    pub cuts: usize,
    pub previous: usize,
    pub first_trial: usize,
    pub updated: usize,
    pub hold: usize,
}
#[derive(Debug, Serialize)]
pub struct BootStudy {
    pub cuts: Vec<PowerCut>,
    pub damaged_object_checks: usize,
    pub damaged_marker_checks: usize,
    pub mixed_role_checks: usize,
    pub input_combinations: usize,
    pub admitted: usize,
    pub held: usize,
    pub confirmed_trials: usize,
    pub unconfirmed_rollbacks: usize,
}
fn label(role: Side) -> &'static str {
    if role == Side::Evcc {
        "EVCC"
    } else {
        "SECC"
    }
}

fn cycle(role: Side, old: usize, result: &mut BootStudy) -> Result<()> {
    use Restart::*;
    let new = 1 - old;
    let mut s = Store::fresh(role, old);
    ensure!(s.restart(role) == Previous);
    let mut m = Marker {
        role,
        sequence: 2,
        state: State::Pending,
        active: new,
        fallback: old,
    };
    for (k, operation) in ["payload", "pending", "trying", "confirmed"]
        .into_iter()
        .enumerate()
    {
        let mut tally = PowerCut {
            role: label(role),
            direction: if old == 0 { "A-B" } else { "B-A" },
            operation,
            cuts: 0,
            previous: 0,
            first_trial: 0,
            updated: 0,
            hold: 0,
        };
        let next = match k {
            0 => inert(role, 2),
            1 => m.pack(),
            2 => {
                m.sequence = 3;
                m.state = State::Trying;
                m.pack()
            }
            3 => {
                m.sequence = 4;
                m.state = State::Confirmed;
                m.pack()
            }
            _ => unreachable!(),
        };
        let before = s;
        let marker = k % 2;
        // Exhaustive partial-prefix writes including zero and full length.
        for cut in 0..=SIZE {
            let mut after = before;
            let target = if k == 0 {
                &mut after.data[new]
            } else {
                &mut after.markers[marker]
            };
            target[..cut].copy_from_slice(&next[..cut]);
            let complete = *target == next;
            let expect = match (k, complete) {
                (0, _) | (1, false) | (2, true) | (3, false) => Previous,
                (1, true) => FirstTrial,
                (2, false) => {
                    if after.markers[0] == before.markers[0] {
                        FirstTrial
                    } else {
                        Previous
                    }
                }
                (3, true) => Updated,
                _ => unreachable!(),
            };
            let actual = after.restart(role);
            ensure!(
                actual == expect,
                "unexpected power-cut result {role:?} {operation} {cut}: {actual:?}"
            );
            ensure!(after.data[old] == inert(role, 1));
            tally.cuts += 1;
            match actual {
                Previous => tally.previous += 1,
                FirstTrial => tally.first_trial += 1,
                Updated => tally.updated += 1,
                Hold => tally.hold += 1,
            }
            if cut == SIZE {
                s = after
            }
        }
        if k > 0 {
            for bit in 0..SIZE * 8 {
                let mut bad = s;
                bad.markers[marker][bit / 8] ^= 1 << (bit % 8);
                ensure!(bad.restart(role) == [Hold, Previous, Previous, Previous][k]);
                result.damaged_marker_checks += 1;
            }
        }
        if k == 1 || k == 3 {
            for bit in 0..SIZE * 8 {
                let mut bad = s;
                bad.data[new][bit / 8] ^= 1 << (bit % 8);
                ensure!(bad.restart(role) == Previous);
                result.damaged_object_checks += 1;
            }
            let opposite = if role == Side::Evcc {
                Side::Secc
            } else {
                Side::Evcc
            };
            ensure!(s.restart(opposite) == Hold);
            let mut wrong = s;
            wrong.data[new] = inert(opposite, 2);
            ensure!(wrong.restart(role) == Previous);
            wrong.data[old] = [0; SIZE];
            ensure!(wrong.restart(role) == Hold);
            result.mixed_role_checks += 3;
        }
        if k == 2 {
            ensure!(s.restart(role) == Previous);
            result.unconfirmed_rollbacks += 1;
        }
        if k == 3 {
            ensure!(s.restart(role) == Updated);
            result.confirmed_trials += 1;
        }
        ensure!(
            tally.hold == 0
                && tally.cuts == 97
                && tally.cuts == tally.updated + tally.previous + tally.first_trial
        );
        result.cuts.push(tally);
    }
    Ok(())
}
/// Panels have independent copies of this synthetic store. The final grid
/// checks role, harness, fixed PD readiness, supervisor health and service
/// readiness as booleans. It never grants physical permission.
pub fn boot_study() -> Result<BootStudy> {
    let mut result = BootStudy {
        cuts: Vec::new(),
        damaged_object_checks: 0,
        damaged_marker_checks: 0,
        mixed_role_checks: 0,
        input_combinations: 0,
        admitted: 0,
        held: 0,
        confirmed_trials: 0,
        unconfirmed_rollbacks: 0,
    };
    for role in [Side::Evcc, Side::Secc] {
        for slot in 0..2 {
            cycle(role, slot, &mut result)?;
        }
        for bits in 0..256u16 {
            let on = |i| bits & (1u16 << i) != 0u16;
            let tag = Side::from_straps(on(0), on(1));
            let cable = Harness::from_keys(on(2), on(3));
            let (pd, supervisor, service, load_absent) = (on(4), on(5), on(6), on(7));
            let eligible =
                tag == Some(role) && cable.is_some() && pd && supervisor && service && load_absent;
            let admitted = matches!((role, bits & 3), (Side::Evcc, 2) | (Side::Secc, 1))
                && matches!(bits & 12, 4 | 8)
                && bits & 240 == 240;
            ensure!(eligible == admitted);
            result.input_combinations += 1;
            if eligible {
                result.admitted += 1
            } else {
                result.held += 1
            }
        }
    }
    ensure!(result.admitted == 4 && result.held == 508);
    ensure!(result.cuts.iter().map(|v| v.cuts).sum::<usize>() == 1552);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_role_and_bank_has_a_recovery_path() {
        let v = boot_study().unwrap();
        assert_eq!(v.cuts.len(), 16);
        assert_eq!(v.damaged_object_checks, 6144);
        assert_eq!(v.damaged_marker_checks, 9216);
        assert_eq!(v.unconfirmed_rollbacks, 4);
        assert_eq!(v.confirmed_trials, 4);
        assert_eq!(v.mixed_role_checks, 24);
        for row in v.cuts {
            assert_eq!(row.hold, 0);
            assert_eq!(row.updated, usize::from(row.operation == "confirmed"));
        }
    }
    #[test]
    fn invalid_recovery_metadata_holds() {
        for role in [Side::Evcc, Side::Secc] {
            let mut s = Store::fresh(role, 0);
            s.markers = [[0; SIZE]; 2];
            assert_eq!(s.restart(role), Restart::Hold);
            let mut another = Store::fresh(role, 0);
            another.data[0] = [0; SIZE];
            assert_eq!(another.restart(role), Restart::Hold);
        }
    }
}
