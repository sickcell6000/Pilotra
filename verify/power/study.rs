//! Self-contained generator for offline, low voltage regulator simulation.
//! No electronic device interface, netlist input or files from the Internet.
//! Read only the specific local, published TI model identified in POWER.md.
//! Use a new output directory. Never overwrites existing calculations.
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
const SHA_ORIGINAL: &str = "3145473beb34aaf0f0cf757302b3d0a26c07c43e5c254b6f5e5859f5a1caa35c";
const SHA_NORMALIZED: &str = "a3670d61fed7520f87133f7493202b2d91fc8fe85e942da118f150ad8f3154aa";
fn check(bytes: &[u8], expected: &str) {
    let mut cmd = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    cmd.stdin.take().unwrap().write_all(bytes).unwrap();
    let r = cmd.wait_with_output().unwrap();
    assert!(r.status.success());
    let got = String::from_utf8(r.stdout).unwrap();
    assert_eq!(
        got.split_whitespace().next(),
        Some(expected),
        "incorrect model revision or damaged data"
    );
}
// The source equations stay external. Parentheses only replace extra
// *inner* braces in the .PARAM list. No coefficient is intentionally changed.
fn group(s: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::new();
    for c in s.chars() {
        out.push(match c {
            '{' => {
                depth += 1;
                if depth == 1 {
                    '{'
                } else {
                    '('
                }
            }
            '}' => {
                depth = depth.checked_sub(1).unwrap();
                if depth == 0 {
                    '}'
                } else {
                    ')'
                }
            }
            _ => c,
        })
    }
    assert_eq!(depth, 0);
    out
}
fn normalized(s: &str) -> String {
    let mut lines = Vec::<String>::new();
    for line in s.replace('\r', "").split('\n') {
        if let Some(tail) = line.strip_prefix('+') {
            let x = lines.last_mut().unwrap();
            x.push(' ');
            x.push_str(tail.trim_start());
        } else {
            lines.push(line.to_owned())
        }
    }
    for row in &mut lines {
        if row.trim_start().to_ascii_lowercase().starts_with(".param") {
            *row = group(row);
        }
    }
    let full = lines.join("\n");
    assert_eq!(full.matches("0 .5").count(), 3);
    full.replace("0 .5", "0.5")
}
#[derive(Clone, Copy, Debug)]
struct Run {
    u: f64,
    esr: u16,
    hi: f64,
    nt: u16,
    xt: u8,
    ft: u8,
    tol: u8,
    resist: bool,
    start: bool,
    reference: bool,
}
const REF: Run = Run {
    u: 101.943,
    esr: 25,
    hi: 2.35,
    nt: 15,
    xt: 4,
    ft: 5,
    tol: 3,
    resist: false,
    start: false,
    reference: false,
};
impl Run {
    fn netlist(self) -> String {
        let (title, supply, rs, ci, lower, pull, lo, vin, fall, end) = if self.reference {
            (
                "TI Figure 8-4 comparison only (NOT B1)",
                "24",
                0.025,
                20.,
                "",
                100,
                1.,
                24,
                380,
                560,
            )
        } else {
            (
                "Isolated synthetic 5V rail load test",
                if self.start {
                    "PWL(0 0 10u 0 510u 9)"
                } else {
                    "9"
                },
                0.08,
                76.172,
                "Renb en 0 23.7k\n",
                47,
                1.15,
                9,
                340,
                500,
            )
        };
        let (mode, v0, i0, t1, t2, finish, pre, uic) = if self.start {
            (0, 0, 0, 5420, 5580, 5740, "0 0 5.1m 0 5.12m", "")
        } else {
            (1, vin, 5, 180, fall, end, "0", "uic")
        };
        let c = self.u;
        let ro = self.esr;
        let hi = self.hi;
        let dur = (100. * (hi - lo)).round() as u32;
        let t1e = f64::from(t1 * 100 + dur) / 100.;
        let t2e = f64::from(t2 * 100 + dur) / 100.;
        let step = self.nt;
        let mut opts = if self.resist {
            String::from("abstol=1e-10 vntol=1e-6 chgtol=1e-14 rshunt=1e11")
        } else {
            String::from("abstol=5e-9 vntol=1e-5 chgtol=1e-14 gmin=1e-10")
        };
        if self.ft > 0 {
            opts.push_str(&format!(" cshunt={}f", self.ft))
        }
        let tol = f64::from(self.tol) / 1000.;
        format!(
            "{title}
.include ../compat.lib
Vsrc src 0 {supply}
Rsource src bus {rs}
Ri bus cin 0.012
Ci cin 0 {ci}u ic={v0}
Rena bus en 100k
{lower}X1 0 dnc0 dnc1 en fb 0 0 0 pg 0 vcc bus bus rail rail TPSM53604_TRANS MODE={mode} FASTSS=0
Rhigh rail fb 10k
Rlow fb 0 2.49k
Rpull rail pg {pull}k
Ro rail co {ro}m
Co co 0 {c}u ic={i0}
Istep rail 0 PWL({pre} {lo} {t1}u {lo} {t1e}u {hi} {t2}u {hi} {t2e}u {lo})
.options klu method=gear maxord=2 itl4=60 reltol={tol} {opts}
.save v(bus) v(rail) v(en) v(pg) v(x1.sw) v(x1.u2_ss_int) i(vsrc)
.tran {step}n {finish}u 0 {step}n {uic}
.end
"
        )
    }
    fn write(self, dir: &Path, id: &str) {
        let dest = dir.join(id);
        fs::create_dir(&dest).unwrap();
        let s = self.netlist();
        let condition = match id {
            "coldC" => Some("* no imposed host load"),
            "coldD" => Some("Rload rail 0 100"),
            "coldE" | "coldF" | "coldH" => Some("Rload rail 0 10"),
            "coldG" => Some("Rload rail 0 4.35"),
            _ => None,
        };
        let net = if let Some(line) = condition {
            assert!(self.start);
            s.split('\n')
                .map(|v| if v.starts_with("Istep ") { line } else { v })
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            s
        };
        fs::write(dest.join("trial.cir"), net).unwrap();
        fs::write(
            dest.join(".spiceinit"),
            format!("set ngbehavior=ps\nset noaskquit\nset xtrtol={}\n", self.xt),
        )
        .unwrap();
    }
}
fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    assert_eq!(
        args.len(),
        2,
        "expected TI's unmodified TPSM53604_TRANS.LIB and a NEW directory"
    );
    let file = fs::read(&args[0]).unwrap();
    check(&file, SHA_ORIGINAL);
    let lib = normalized(std::str::from_utf8(&file).unwrap());
    check(lib.as_bytes(), SHA_NORMALIZED);
    let out = Path::new(&args[1]);
    fs::create_dir(out).unwrap();
    fs::write(out.join("compat.lib"), lib).unwrap();
    let mut i = 0;
    for u in [67.962, 101.943, 118.3044] {
        for esr in [5, 25, 50] {
            for hi in [2.35, 2.7] {
                i += 1;
                let name = if i == 9 {
                    "a3".into()
                } else {
                    format!("c{i:02}")
                };
                Run { u, esr, hi, ..REF }.write(out, &name);
            }
        }
    }
    for (id, nt, xt, tol, ft, resist) in [
        ("a1", 30, 2, 3, 5, false),
        ("a2", 25, 1, 3, 5, false),
        ("a4", 20, 2, 2, 0, false),
        ("a5", 20, 4, 1, 0, true),
        ("a6", 20, 2, 2, 2, false),
    ] {
        Run {
            nt,
            xt,
            tol,
            ft,
            resist,
            ..REF
        }
        .write(out, id);
    }
    for (id, xt, nt) in [
        ("coldA", 4, 35),
        ("coldB", 2, 35),
        ("coldC", 2, 10),
        ("coldD", 4, 18),
        ("coldE", 4, 18),
        ("coldF", 2, 18),
        ("coldG", 4, 15),
        ("coldH", 4, 8),
    ] {
        Run {
            start: true,
            xt,
            nt,
            ..REF
        }
        .write(out, id);
    }
    for (id, u) in [("vendorN", 94.), ("vendorD", 67.962)] {
        Run {
            reference: true,
            u,
            hi: 3.,
            esr: 5,
            nt: 18,
            ..REF
        }
        .write(out, id);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_param_groups_keep_their_outer_delimiters() {
        assert_eq!(group("gain={{a-b}/{c-d}}"), "gain={(a-b)/(c-d)}");
        assert_eq!(group("x={3} y=4"), "x={3} y=4");
    }
    #[test]
    fn prebiased_and_startup_are_distinct() {
        assert!(REF.netlist().contains("MODE=1 FASTSS=0"));
        assert_eq!(REF.netlist().matches("uic").count(), 1);
        let cold = Run { start: true, ..REF }.netlist();
        assert!(cold.contains("MODE=0 FASTSS=0"));
        assert!(!cold.contains("uic"));
        assert!(cold.contains("PWL(0 0 5.1m 0 5.12m 1.15"));
    }
}
