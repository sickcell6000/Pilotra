// Supplemental offline test module for a scratch copy of bench::power::study.
// Reduce 51 ground and six supply terminals at specified contact resistance,
// retain the other reference ports and solve the existing steady-state load line.
use super::*;
type Mat = Vec<Vec<f64>>;
fn zeros(m: usize, n: usize) -> Mat {
    vec![vec![0.; n]; m]
}
fn inverse(a: &Mat) -> Mat {
    let n = a.len();
    let mut b = a.clone();
    let mut c = zeros(n, n);
    for (i, row) in c.iter_mut().enumerate() {
        row[i] = 1.;
    }
    for i in 0..n {
        // No pivoting needed for these positive definite inputs.
        let v = b[i][i];
        assert!(v > 1e-9);
        for j in 0..n {
            b[i][j] /= v;
            c[i][j] /= v;
        }
        for k in 0..n {
            if i != k {
                let f = b[k][i];
                for j in 0..n {
                    b[k][j] -= f * b[i][j];
                    c[k][j] -= f * c[i][j];
                }
            }
        }
    }
    for (i, row) in a.iter().enumerate() {
        for (j, _) in row.iter().enumerate() {
            assert!(
                (row.iter()
                    .enumerate()
                    .map(|(k, v)| v * c[k][j])
                    .sum::<f64>()
                    - f64::from(i == j))
                .abs()
                    < 1e-8
            );
        }
    }
    c
}
fn matrix(role: &str, net: &str) -> (Vec<&'static str>, Mat) {
    let text = if net == "DGND" {
        include_str!("returns.csv")
    } else {
        include_str!("terminals.csv")
    };
    let mut matches = text
        .lines()
        .skip(1)
        .map(|x| x.split(',').collect::<Vec<_>>())
        .filter(|s| s[0] == role && s[1] == net);
    let row = matches.next().unwrap();
    assert!(matches.next().is_none());
    let order = row[2].split_ascii_whitespace().collect::<Vec<_>>();
    let n = order.len();
    let cells = row[3]
        .split_ascii_whitespace()
        .map(|x| x.parse::<f64>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(cells.len(), n * n);
    (order, cells.chunks(n).map(|x| x.to_vec()).collect())
}
// Z+R in milliohms at a reference copper temperature. The original load line
// subsequently scales copper by tf. The contact scenario itself stays fixed.
fn reduce(
    role: &str,
    net: &'static str,
    r: f64,
    tf: f64,
    m: &mut Matrix,
) -> (Vec<&'static str>, Vec<&'static str>, Mat) {
    let (ports, mut a) = matrix(role, net);
    let mut names = Vec::new();
    let mut group = Vec::new();
    let mut count = 0;
    for (j, &name) in ports.iter().enumerate() {
        let common = name.starts_with('g') || net == "V5_HOST";
        if common {
            a[j][j] += r / tf;
            count += 1;
        }
        let label = if common { "cm4" } else { name };
        if !names.contains(&label) {
            names.push(label);
        }
        group.push(names.iter().position(|&k| k == label).unwrap());
    }
    assert_eq!(count, if net == "V5_HOST" { 6 } else { 51 });
    let n = names.len();
    let g = inverse(&a);
    let mut combined = zeros(n, n);
    let mut y = zeros(ports.len(), n);
    for (i, row) in g.iter().enumerate() {
        for (j, &v) in row.iter().enumerate() {
            combined[group[i]][group[j]] += v;
            y[i][group[j]] += v;
        }
    }
    let z = inverse(&combined);
    let mut coeff = zeros(ports.len(), n);
    for (i, row) in y.iter().enumerate() {
        for j in 0..n {
            coeff[i][j] = row.iter().enumerate().map(|(k, v)| v * z[k][j]).sum();
        }
    }
    for (i, &name) in names.iter().enumerate() {
        for (j, &branch) in names.iter().enumerate() {
            let total = coeff
                .iter()
                .zip(&group)
                .filter(|&(_, &gr)| gr == i)
                .map(|(row, _)| row[j])
                .sum::<f64>();
            assert!((total - f64::from(i == j)).abs() < 1e-7);
            let old = m.insert((net, name, branch), z[i][j]).unwrap();
            if r == 0. {
                assert!((z[i][j] - old).abs() < 0.2);
            }
        }
    }
    (ports, names, coeff)
}
fn largest(
    dist: &(Vec<&'static str>, Vec<&'static str>, Mat),
    ground: bool,
    curr: &[(&str, f64)],
) -> (&'static str, f64) {
    let (pts, names, rows) = dist;
    let mut peak = ("", 0.);
    for (&name, row) in pts.iter().zip(rows) {
        if ground && !name.starts_with('g') {
            continue;
        }
        let amps: f64 = curr
            .iter()
            .map(|(key, v)| v * row[names.iter().position(|t| t == key).unwrap()])
            .sum();
        if amps.abs() > peak.1 {
            peak = (name, amps.abs());
        }
    }
    peak
}
#[test]
fn post_load_contacts() {
    let path = std::env::var_os("ENDPOINTS").expect("new result file");
    let mut data=String::from("board,edge,load_A,contact_mohm,ground_contacts,old_5V_at_host_V,new_5V_at_host_V,new_minus_old_mV,source_A,buck_input_V,peak_5V_pin,peak_5V_mA,peak_return_pin,peak_return_mA,root_residual_V\n");
    for role in ROLES {
        let m = read(role);
        for (sign, edge, input) in [(-1., "low", LOW), (1., "high", HIGH)] {
            for load in [1.15, 2.35, 2.70] {
                let p = Power {
                    rail_sign: sign,
                    v_oc: input,
                    ..loaded(load)
                };
                let tf = 1. + 0.00393 * (p.temp - 20.);
                let old = solve_dc(p, role, &m).unwrap();
                assert!((old.cm4 - operating(p, role, &m).cm4).abs() < 1e-9);
                for r in [0., 10., 20., 30., 60., 90.] {
                    let mut net = m.clone();
                    let v5 = reduce(role, "V5_HOST", r, tf, &mut net);
                    let g = reduce(role, "DGND", r, tf, &mut net);
                    let new = solve_dc(p, role, &net).unwrap();
                    let it = operating(p, role, &net);
                    assert!((new.cm4 - it.cm4).abs() < 1e-9 && (new.pcb9 - it.pcb9).abs() < 1e-9);
                    let bus = new.pcb9;
                    let vreg =
                        buck_set(sign) * (1. + sign * (0.0015 + 0.0006)) + sign * (0.025 + 0.0005);
                    let main = vreg * load / (p.buck * bus);
                    let ir = if role == "SECC" {
                        0.040 + 12. * (12. / 910. + p.i_cp) / (p.iso * bus)
                    } else {
                        0.
                    };
                    let mut drives = vec![
                        ("buck", main - load),
                        ("cm4", load - p.i_plc - p.i_ctl),
                        ("plc", p.i_plc),
                        ("iso", p.i_ctl),
                        ("aux", new.iin - 0.02 - main - 2. * ir),
                    ];
                    if role == "SECC" {
                        drives.extend([("plus", ir), ("minus", ir)]);
                    }
                    let (vp, iv) = largest(&v5, false, &[("cm4", load)]);
                    let (gp, ig) = largest(&g, true, &drives);
                    let rail = Rail { m: &net, tf };
                    let check = vreg
                        - rail.drop_v("V5_HOST", "cm4", &[("cm4", load)])
                        - rail.drop_v("DGND", "cm4", &drives)
                        + rail.drop_v("DGND", "buck", &drives);
                    assert!((check - new.cm4).abs() < 1e-9);
                    writeln!(data,"{role},{edge},{load},{r},51,{:.10},{:.10},{:.7},{:.8},{:.8},{vp},{:.6},{gp},{:.6},{:.3e}",old.cm4,new.cm4,1000.*(new.cm4-old.cm4),new.iin,new.pcb9,1000.*iv,1000.*ig,new.delta).unwrap();
                }
            }
        }
    }
    assert_eq!(data.lines().count(), 73);
    let mut file = std::fs::File::create_new(path).unwrap();
    std::io::Write::write_all(&mut file, data.as_bytes()).unwrap();
}
