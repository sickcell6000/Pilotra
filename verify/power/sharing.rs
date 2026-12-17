//! Read-only current sharing screen from reduced copper impedance matrices.
//! R denotes assumed series resistance at the mating interface, not a measured lot.
//! The far side of each contact group is treated as equipotential.
use std::{fmt::Write, fs, path::PathBuf};

const INPUT: &str = include_str!("terminals.csv");
const UNIFORM: [u16; 6] = [0, 10, 20, 30, 60, 90];
const SPLIT: [(u16, u16); 5] = [(10, 15), (10, 20), (20, 30), (20, 40), (60, 90)];
fn patterns<const N: usize>() -> Vec<[u16; N]> {
    let mut out: Vec<_> = UNIFORM.iter().map(|&v| [v; N]).collect();
    for (a, b) in SPLIT {
        for m in 1..((1 << N) - 1) {
            out.push(std::array::from_fn(
                |j| if m & (1 << j) > 0 { b } else { a },
            ));
        }
    }
    out
}
fn copper<const N: usize>(board: &str, rail: &str) -> [[f64; N]; N] {
    let cells: Vec<_> = INPUT
        .lines()
        .skip(1)
        .filter_map(|row| {
            let fields = row.split(',').collect::<Vec<_>>();
            if fields[0] != board || fields[1] != rail {
                return None;
            }
            assert_eq!(
                fields[2],
                if N == 6 {
                    "p77 p79 p81 p83 p85 p87"
                } else {
                    "p86 plc iso"
                }
            );
            Some(
                fields[3]
                    .split_whitespace()
                    .map(|s| s.parse::<f64>().unwrap())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].len(), N * N);
    std::array::from_fn(|i| std::array::from_fn(|j| cells[0][i * N + j]))
}
// Solve (Z + diag(R)) i = 1 by Cholesky factorization. Normalize to one
// ampere, then verify the common voltage at all contacts independently.
fn split<const N: usize>(z: &[[f64; N]; N], r: [u16; N]) -> ([f64; N], f64) {
    let mut a = *z;
    for (j, row) in a.iter_mut().enumerate() {
        row[j] += f64::from(r[j]);
    }
    let mut l = [[0.0; N]; N];
    for i in 0..N {
        for j in 0..=i {
            let residual = a[i][j] - (0..j).map(|k| l[i][k] * l[j][k]).sum::<f64>();
            l[i][j] = if j == i {
                assert!(residual > 0.);
                residual.sqrt()
            } else {
                residual / l[j][j]
            };
        }
    }
    let mut x = [0.; N];
    for i in 0..N {
        x[i] = (1. - (0..i).map(|k| l[i][k] * x[k]).sum::<f64>()) / l[i][i]
    }
    for i in (0..N).rev() {
        x[i] = (x[i] - (i + 1..N).map(|k| l[k][i] * x[k]).sum::<f64>()) / l[i][i]
    }
    let equivalent = 1. / x.iter().sum::<f64>();
    let fractions = x.map(|i| i * equivalent);
    assert!(fractions.iter().all(|&i| i > 0.));
    assert!((fractions.iter().sum::<f64>() - 1.).abs() < 1e-10);
    for row in a {
        let drop = row.iter().zip(fractions).map(|(a, b)| a * b).sum::<f64>();
        assert!((drop - equivalent).abs() < 1e-8);
    }
    (fractions, equivalent)
}
fn v5(board: &str, s: &mut String) {
    let z = copper::<6>(board, "V5_HOST");
    for r in patterns::<6>() {
        let (frac, equiv) = split(&z, r);
        let (j, &largest) = frac
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        let resistors = r.map(|v| v.to_string()).join(",");
        for load in [500, 1150, 1500, 1800, 2000, 2350, 2500, 2700, 3300] {
            let i = f64::from(load);
            let current = frac.map(|x| format!("{:.6}", i * x)).join(",");
            let peak = i * largest;
            let offset = equiv * i / 1000.;
            let pin = j * 2 + 77;
            let line = 300. / largest;
            let within = peak <= 300. + 1e-9;
            writeln!(s,"{board},{load},{resistors},{current},{pin},{peak:.6},{line:.6},{offset:.6},{within}").unwrap();
        }
    }
}
// Reference node 84 is grounded in the three-port copper solve. Loads
// withdraw current, while pin 86 supplies it. The terminal voltage
// difference must equal the difference in the two series drops.
fn v3(board: &str, s: &mut String) {
    let z = copper::<3>(board, "V3_SYS");
    for [r0, r1] in patterns::<2>() {
        let (a, b) = (f64::from(r0), f64::from(r1));
        for plc in [150, 200, 250, 300, 400, 450, 500, 550, 575, 600] {
            for ctrl in [12, 25] {
                let (p, c) = (f64::from(plc), f64::from(ctrl));
                let total = p + c;
                let i1 = (a * total + z[0][1] * p + z[0][2] * c) / (a + b + z[0][0]);
                let i0 = total - i1;
                let delta = z[0][0] * i1 - z[0][1] * p - z[0][2] * c;
                assert!(i0 > 0. && i1 > 0. && (delta - a * i0 + b * i1).abs() < 1e-8);
                let offset = (a * i0 + z[1][1] * p + z[1][2] * c - z[1][0] * i1) / 1000.;
                let peak = i0.max(i1);
                writeln!(
                    s,
                    "{board},{plc},{ctrl},{r0},{r1},{i0:.6},{i1:.6},{peak:.6},{offset:.6},{},{}",
                    total <= 600.,
                    peak <= 300. + 1e-9
                )
                .unwrap();
            }
        }
    }
}
fn main() {
    let dir = PathBuf::from(std::env::args_os().nth(1).expect("new result directory"));
    let mut host=String::from("board,load_mA,R77,R79,R81,R83,R85,R87,I77_mA,I79_mA,I81_mA,I83_mA,I85_mA,I87_mA,peak_pin,peak_mA,total_at_peak_300mA_mA,positive_drop_mV,conditional_within_300mA\n");
    let mut peripheral=String::from("board,PLC_mA,control_mA,R84,R86,I84_mA,I86_mA,peak_mA,positive_drop_to_PLC_mV,total_within_600mA,each_within_300mA\n");
    for role in ["EVCC", "SECC"] {
        v5(role, &mut host);
        v3(role, &mut peripheral)
    }
    assert_eq!(host.lines().count(), 5689);
    assert_eq!(peripheral.lines().count(), 641);
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("host.csv"), host).unwrap();
    fs::write(dir.join("peripheral.csv"), peripheral).unwrap();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn even_split_and_parallel_total() {
        let a = [[4., 2.], [2., 4.]];
        let (v, d) = split(&a, [20, 20]);
        assert!((v[0] - 0.5).abs() < 1e-11);
        assert!((d - 13.).abs() < 1e-11);
        let (v, _) = split(&a, [10, 20]);
        assert!((v[0] - 22. / 34.).abs() < 1e-11)
    }
    #[test]
    fn combinations_are_unique() {
        use std::collections::BTreeSet;
        assert_eq!(
            patterns::<6>().into_iter().collect::<BTreeSet<_>>().len(),
            316
        );
        assert_eq!(
            patterns::<2>().into_iter().collect::<BTreeSet<_>>().len(),
            16
        );
    }
    #[test]
    fn equal_series_and_one_lower_contact_differ() {
        for role in ["EVCC", "SECC"] {
            let a = copper::<6>(role, "V5_HOST");
            assert!(split(&a, [20; 6]).0.iter().all(|v| v * 1150. < 200.));
            assert!(split(&a, [20, 20, 20, 10, 20, 20]).0[3] * 1150. > 300.);
        }
    }
}
