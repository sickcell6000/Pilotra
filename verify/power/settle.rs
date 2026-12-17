// Additional observations from the cold-start interval, up to 5100 us only.
// The PG comparator is a diagnostic model observation, not a host enable signal.
use super::*;
const LEVEL: f64 = 4.75;
const LIMIT: f64 = 5100.;
#[derive(Default)]
struct Start {
    first: Option<f64>,
    last: Option<f64>,
    low: Option<f64>,
    durations: Vec<f64>,
    pg: Option<f64>,
    after_pg: Option<f64>,
    low_after_pg: f64,
}
fn clip(a: Sample, b: Sample, us: f64) -> Sample {
    let f = a.fraction(b, us);
    Sample {
        us,
        out: lerp(a.out, b.out, f),
        pg: lerp(a.pg, b.pg, f),
        ..a
    }
}
fn between(a: Sample, b: Sample) -> f64 {
    assert!((a.out < LEVEL) != (b.out < LEVEL));
    lerp(a.us, b.us, (LEVEL - a.out) / (b.out - a.out))
}
impl Start {
    fn update(&mut self, a: Sample, b: Sample) {
        assert!(a.us <= b.us);
        if a.us >= LIMIT || b.us == a.us {
            return;
        }
        let b = if b.us > LIMIT { clip(a, b, LIMIT) } else { b };
        if a.out < LEVEL && b.out >= LEVEL {
            let up = between(a, b);
            self.first.get_or_insert(up);
            self.last = Some(up);
            if let Some(begin) = self.low.take() {
                assert!(up >= begin);
                self.durations.push(up - begin);
            }
        } else if a.out >= LEVEL && b.out < LEVEL {
            assert!(self.first.is_some() && self.low.is_none());
            self.low = Some(between(a, b));
        }
        if self.pg.is_none() && b.out >= 4.5 && b.pg > 0.5 * b.out {
            self.pg = Some(b.us);
        }
        if let Some(t) = self.pg {
            self.after_pg = Some(self.after_pg.map_or(b.out, |v| v.min(b.out)));
            if a.us >= t {
                self.low_after_pg += match (a.out < LEVEL, b.out < LEVEL) {
                    (true, true) => b.us - a.us,
                    (true, false) => between(a, b) - a.us,
                    (false, true) => b.us - between(a, b),
                    _ => 0.,
                };
            }
        }
    }
    fn csv(&self) -> String {
        let format = |v: Option<f64>| v.map(|n| format!("{n:.8}")).unwrap_or_default();
        let sum: f64 = self.durations.iter().sum();
        let worst = self.durations.iter().copied().max_by(f64::total_cmp);
        let held = self.last.filter(|_| self.low.is_none()).map(|t| LIMIT - t);
        let span = self.first.zip(self.last).map(|(a, b)| b - a);
        // These specific cases either reach and recover by LIMIT, or never reach.
        assert!(self.low.is_none());
        let intervals = self.durations.len();
        let fields = [
            self.first,
            self.last,
            span,
            self.first.map(|_| sum),
            worst,
            held,
            self.pg,
            self.after_pg,
            self.pg.map(|_| self.low_after_pg),
        ]
        .map(format);
        format!("{intervals},{}", fields.join(","))
    }
}
pub(super) fn run() {
    let mut f = BufReader::with_capacity(262144, File::open("trace.raw").unwrap());
    let size = read_header(&mut f);
    let mut a = frame(&mut f);
    assert!(a.us >= 0. && a.us < 0.1 && a.out < 0.5);
    let mut v = Start::default();
    for _ in 1..size {
        let b = frame(&mut f);
        assert!(b.us >= a.us && b.us - a.us < 0.25);
        v.update(a, b);
        a = b;
    }
    assert!(f.fill_buf().unwrap().is_empty());
    assert!((a.us - 5740.).abs() < 0.00001);
    println!("{}", v.csv());
}
#[cfg(test)]
mod tests {
    use super::*;
    fn at(us: f64, out: f64, pg: f64) -> Sample {
        Sample {
            us,
            bus: 9.,
            out,
            pg,
            sw: 0.,
            source: 0.,
        }
    }
    #[test]
    fn recovered_duration_and_boundary() {
        let mut s = Start::default();
        let a = [
            at(5094., 4.5, 0.),
            at(5096., 5., 0.),
            at(5098., 4.5, 4.),
            at(5100., 5., 4.),
            at(5102., 0., 0.),
        ];
        for w in a.windows(2) {
            s.update(w[0], w[1]);
        }
        assert_eq!(s.first, Some(5095.));
        assert_eq!(s.last, Some(5099.));
        assert_eq!(s.durations, [2.]);
        assert_eq!(s.low_after_pg, 1.);
        assert_eq!(s.after_pg, Some(4.5));
        assert_eq!(s.csv().split(',').count(), 10);
    }
    #[test]
    fn crossing_after_window_ignored() {
        let mut s = Start::default();
        s.update(at(5099., 4.5, 0.), at(5103., 5., 5.));
        assert!(s.first.is_none() && s.last.is_none());
        assert_eq!(s.csv(), "0,,,,,,,,,");
    }
}
