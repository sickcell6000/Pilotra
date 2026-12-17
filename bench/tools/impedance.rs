//! Read-only cross-check of the existing USB screening cases. No trace
//! optimizer or board exporter. rustc --edition=2021 -O impedance.rs -o check-usb
//! ./check-usb NEW_DIR
//!
//! Independent, non-uniform, boundary-aligned 2-D electrostatic solve.
//! Between the symmetry plane and the far boundary the right conductor
//! is +1 V. Integrate field energy and independently sum conductor flux.
//! Units of length cancel in capacitance per length. This is a cross section,
//! not a channel or compliance simulation. Output is not a release verdict.
use std::{env, error::Error, fmt::Write as _, fs, path::PathBuf};
const INPUT: &str = include_str!("../../reports/usb-screen.csv");
const VAC: f64 = 8.8541878128; // pF/m
const C: f64 = 299792458.;
const MASK: f64 = 0.01524; // nominal CAD thickness in mm
const DKM: f64 = 3.8;
#[derive(Clone, Copy)]
struct Section<'a> {
    id: &'a str,
    width: f64,
    gap: f64,
    height: f64,
    dk: f64,
    copper: f64,
    previous: f64,
}
fn cases() -> Vec<Section<'static>> {
    let v = INPUT
        .lines()
        .skip(1)
        .filter_map(|l| {
            let q = l.split(',').collect::<Vec<_>>();
            if q[0] != "nominal" && !q[0].starts_with("corner") {
                return None;
            }
            let f = |i: usize| q[i].parse::<f64>().unwrap();
            assert!((f(1) + f(2) - 0.4).abs() < 1e-9);
            Some(Section {
                id: q[0],
                width: f(1),
                gap: f(2),
                height: f(3),
                dk: f(4),
                copper: f(5),
                previous: f(7),
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(v.len(), 17);
    v
}
fn grid(mut stops: Vec<f64>, max_cell: f64, remote: f64) -> Vec<f64> {
    stops.sort_by(f64::total_cmp);
    stops.dedup();
    let mut result = vec![0.];
    let mut lo = 0f64;
    for hi in stops {
        assert!(hi > lo);
        let n = ((hi - lo) / max_cell).ceil() as usize;
        for j in 1..n {
            result.push(lo + (hi - lo) * (j as f64 / n as f64));
        }
        result.push(hi);
        lo = hi;
    }
    let mut step = max_cell;
    while lo < remote {
        step *= 1.1;
        if lo + 1.3 * step >= remote {
            lo = remote
        } else {
            lo += step
        };
        result.push(lo);
    }
    result
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Coat {
    Air,
    Bare,
    Conformal,
    Fill,
}
struct Solve {
    cap: f64,
    n: usize,
    it: usize,
    gap: f64,
}
#[derive(Default, Clone, Copy)]
struct Row {
    p: usize,
    l: f64,
    r: f64,
    b: f64,
    t: f64,
    inv: f64,
}
fn solve(s: Section, mesh: f64, far: f64, film: Coat) -> Solve {
    let (l, r, h, t) = (
        s.gap / 2.,
        s.gap / 2. + s.width,
        s.height,
        s.height + s.copper,
    );
    let x = grid(vec![l - MASK, l, r, r + MASK, r + 0.06], mesh, far);
    let y = grid(vec![h, h + MASK, t, t + MASK, t + 0.06], mesh, far);
    let nx = x.len();
    let ny = y.len();
    let len = nx * ny;
    let mut fixed = vec![false; len];
    let mut volts = vec![0.; len];
    let mut ex = vec![0.; len];
    let mut ey = vec![0.; len];
    for (j, &yj) in y.iter().enumerate() {
        for (i, &xi) in x.iter().enumerate() {
            let a = j * nx + i;
            if i == 0 || j == 0 {
                fixed[a] = true;
            }
            if (l..=r).contains(&xi) && (h..=t).contains(&yj) {
                fixed[a] = true;
                volts[a] = 1.;
            }
            if i + 1 == nx || j + 1 == ny {
                continue;
            }
            let dx = x[i + 1] - xi;
            let dy = y[j + 1] - yj;
            let xc = xi + dx * 0.5;
            let yc = yj + dy * 0.5;
            let dk = if film == Coat::Air {
                1.
            } else if yc < h {
                s.dk
            } else if (film == Coat::Fill && yc < t + MASK)
                || (film == Coat::Conformal
                    && (yc < h + MASK || ((l - MASK..=r + MASK).contains(&xc) && yc < t + MASK)))
            {
                DKM
            } else {
                1.
            };
            let w = 0.5 * dk * dy / dx;
            let u = 0.5 * dk * dx / dy;
            ex[a] += w;
            ex[a + nx] += w;
            ey[a] += u;
            ey[a + 1] += u;
        }
    }
    // Top and outer side have natural (zero normal flux) termination.
    let mut nodes = Vec::with_capacity(len);
    // Padded volts permit the zero-weight terms of the top/right boundary.
    volts.resize(len + nx, 0.);
    for p in 0..len {
        if fixed[p] {
            continue;
        }
        let (l, r, b, t) = (ex[p - 1], ex[p], ey[p - nx], ey[p]);
        nodes.push(Row {
            p,
            l,
            r,
            b,
            t,
            inv: 1. / (l + r + b + t),
        });
    }
    let omega = 2. / (1. + (std::f64::consts::PI / nx.max(ny) as f64).sin());
    let mut it = 0;
    loop {
        let mut err: f64 = 0.;
        for &Row { p, l, r, b, t, inv } in &nodes {
            let target =
                (l * volts[p - 1] + r * volts[p + 1] + b * volts[p - nx] + t * volts[p + nx]) * inv;
            let delta = omega * (target - volts[p]);
            err = err.max(delta.abs());
            volts[p] += delta;
        }
        it += 1;
        assert!(err.is_finite() && it < 30000, "failed to converge");
        if err < 2e-10 {
            break;
        }
    }
    let mut energy = 0f64;
    let mut flux = 0f64;
    for p in 0..len {
        for (other, w) in [(p + 1, ex[p]), (p + nx, ey[p])] {
            if w == 0. {
                continue;
            }
            let d = volts[p] - volts[other];
            energy += w * d * d;
            if fixed[p] && volts[p] == 1. {
                flux += w * d;
            }
            if fixed[other] && volts[other] == 1. {
                flux -= w * d;
            }
        }
    }
    let gap = (energy - flux).abs() / energy;
    assert!(energy > 0. && gap < 2e-6, "flux/energy gap {gap}");
    Solve {
        cap: energy * VAC,
        n: len,
        it,
        gap,
    }
}
fn run(q: Section, mesh: f64, far: f64) -> String {
    let air = solve(q, mesh, far, Coat::Air);
    let mut out = String::new();
    for film in [Coat::Bare, Coat::Conformal, Coat::Fill] {
        let sample = solve(q, mesh, far, film);
        let z = 2e12 / (C * (air.cap * sample.cap).sqrt());
        assert!(sample.cap > air.cap && sample.cap / air.cap <= q.dk + 1e-6);
        writeln!(
            out,
            "{},{film:?},{:.2},{far:.1},{},{},{:.6},{:.6},{:.9},{:.6},{:.4},{:.6},{}",
            q.id,
            mesh * 1000.,
            sample.n,
            air.it.max(sample.it),
            air.cap,
            sample.cap,
            sample.gap.max(air.gap),
            z,
            q.previous,
            z - q.previous,
            (81.0..=99.0).contains(&z)
        )
        .unwrap();
    }
    out
}
fn main() -> Result<(), Box<dyn Error>> {
    let dir = PathBuf::from(env::args_os().nth(1).ok_or("provide new directory")?);
    fs::create_dir(&dir)?;
    let mut jobs = vec![];
    for q in cases() {
        jobs.push((q, 0.004, 2.));
        jobs.push((q, 0.002, 2.));
        if q.id == "nominal" {
            jobs.push((q, 0.002, 4.));
            jobs.push((q, 0.001, 2.));
        }
    }
    let mut table=String::from("case,film,max_cell_um,range_mm,nodes,max_iterations,air_pF_per_m,loaded_pF_per_m,energy_flux_rel_error,Zdiff_ohm,previous_ohm,delta_ohm,in_project_band\n");
    for group in jobs.chunks(4) {
        let joins = group
            .iter()
            .map(|&(section, h, d)| std::thread::spawn(move || run(section, h, d)))
            .collect::<Vec<_>>();
        for h in joins {
            table.push_str(&h.join().expect("field study failed"))
        }
        println!("Complete {} sections", table.lines().count() - 1);
    }
    let file = dir.join("usb-field.csv");
    fs::write(file, table)?;
    Ok(())
}
#[test]
fn vacuum_equivalence_and_partially_loaded_bound() {
    let mut sample = cases()[0];
    let a = solve(sample, 0.006, 2., Coat::Air).cap;
    sample.dk = 1.;
    let b = solve(sample, 0.006, 2., Coat::Bare).cap;
    assert_eq!(a, b);
    sample.dk = DKM;
    let c = solve(sample, 0.006, 2., Coat::Fill).cap;
    assert!(c > a && c < a * DKM);
}
