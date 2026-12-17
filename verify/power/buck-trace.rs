//! Offline reduction of a local, synthetic regulator trace from ngspice.
//! Fixed eight-channel, real, little-endian simulation records only.
//! Neither the electrical model nor a device interface is part of this reader.
use std::fs::File;
use std::io::{BufRead, BufReader, Read};

#[derive(Clone, Copy, Debug)]
struct Sample {
    us: f64,
    bus: f64,
    out: f64,
    pg: f64,
    sw: f64,
    source: f64,
}
fn lerp(a: f64, b: f64, x: f64) -> f64 {
    a + (b - a) * x
}
impl Sample {
    fn fraction(&self, b: Self, t: f64) -> f64 {
        ((t - self.us) / (b.us - self.us)).clamp(0., 1.)
    }
    fn crossing(&self, b: Self, target: f64) -> f64 {
        assert!(self.out < target && b.out >= target);
        lerp(self.us, b.us, (target - self.out) / (b.out - self.out))
    }
}
#[derive(Debug)]
struct Window {
    left: f64,
    right: f64,
    width: f64,
    integral: f64,
    min: f64,
    max: f64,
    tmin: f64,
    tmax: f64,
    min_pg: f64,
    min_bus: f64,
    max_i: f64,
    edges: u32,
}
impl Window {
    fn new(left: f64, right: f64) -> Self {
        assert!(right > left);
        Self {
            left,
            right,
            width: 0.,
            integral: 0.,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            tmin: 0.,
            tmax: 0.,
            min_pg: f64::INFINITY,
            min_bus: f64::INFINITY,
            max_i: f64::NEG_INFINITY,
            edges: 0,
        }
    }
    fn observe(&mut self, a: Sample, b: Sample) {
        let l = a.us.max(self.left);
        let r = b.us.min(self.right);
        if r <= l {
            return;
        }
        // Interpolate exactly at both limits. Averages are time-weighted, as
        // SPICE sample density increases during switching transients.
        let mut sum = 0.;
        for t in [l, r] {
            let f = a.fraction(b, t);
            let out = lerp(a.out, b.out, f);
            if out < self.min {
                self.min = out;
                self.tmin = t;
            }
            if out > self.max {
                self.max = out;
                self.tmax = t;
            }
            self.min_pg = self.min_pg.min(lerp(a.pg, b.pg, f));
            self.min_bus = self.min_bus.min(lerp(a.bus, b.bus, f));
            self.max_i = self.max_i.max(lerp(a.source, b.source, f));
            sum += out
        }
        self.width += r - l;
        self.integral += (r - l) * sum / 2.;
        if a.sw < 0.5 * a.bus && b.sw >= 0.5 * b.bus && b.us <= self.right {
            self.edges += 1
        }
    }
    fn mean(&self) -> f64 {
        assert!(
            (self.width - (self.right - self.left)).abs() < 1e-6,
            "missing samples {self:?}"
        );
        self.integral / self.width
    }
    fn ripple_mv(&self) -> f64 {
        1000. * (self.max - self.min)
    }
}
fn read_header<R: BufRead>(r: &mut R) -> usize {
    let mut count = 0;
    let mut channels = Vec::new();
    let mut line = String::new();
    let mut transient = false;
    let mut real = false;
    loop {
        line.clear();
        assert!(r.read_line(&mut line).unwrap() > 0);
        if line.trim() == "Binary:" {
            break;
        }
        if line.starts_with("No. Points:") {
            count = line.split_once(':').unwrap().1.trim().parse().unwrap()
        }
        if line.starts_with("Plotname: Transient Analysis") {
            transient = true
        }
        if line.starts_with("Flags: real") {
            real = true
        }
        if line.starts_with('\t') {
            let mut s = line.split_whitespace();
            assert_eq!(s.next().unwrap().parse::<usize>().unwrap(), channels.len());
            channels.push(s.next().unwrap().to_string())
        }
    }
    assert!(transient && real && count > 0);
    assert_eq!(
        channels,
        [
            "time",
            "v(bus)",
            "v(rail)",
            "v(en)",
            "v(pg)",
            "v(x1.sw)",
            "v(x1.u2_ss_int)",
            "i(vsrc)"
        ]
    );
    count
}
fn frame<R: Read>(rd: &mut R) -> Sample {
    let mut a = [0u8; 64];
    rd.read_exact(&mut a).unwrap();
    let vs = a.as_chunks::<8>().0;
    let value = |i: usize| f64::from_le_bytes(vs[i]);
    assert!((0..8).all(|i| value(i).is_finite()));
    Sample {
        us: 1e6 * value(0),
        bus: value(1),
        out: value(2),
        pg: value(4),
        sw: value(5),
        source: -value(7),
    }
}
mod settle;
const COLUMNS:&str="points,t_end_us,largest_dt_ns,pre_mean_V,pre_pp_mV,up_min_V,up_max_V,up_valley_us,loaded_mean_V,loaded_pp_mV,down_min_V,down_max_V,down_peak_us,final_mean_V,final_pp_mV,drop_mV,rise_mV,min_bus_V,peak_source_A,min_pg_V,mid_switch_MHz,min_rail_V,max_rail_V,nominal_window,ten_pct_us,ninety_pct_us,first_4p75_us,rise_10_90_us,max_backtrack_before_4p75_mV,minimum_after_4p75_V,pg_half_rail_us,start_peak_source_A,peak_to_5100us_V,peak_time_us,at_5100us_V,recrossings_to_5100us,first_dip_us";
fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--startup-window"] {
        settle::run();
        return;
    }
    if args == ["--header"] {
        println!("{COLUMNS}");
        return;
    }
    assert_eq!(
        args.len(),
        4,
        "start, duration, tail in microseconds; cold (1) or prebiased (0)"
    );
    let x = |i: usize| args[i].parse::<f64>().unwrap();
    let start = x(0);
    let fall = start + x(1);
    let end = fall + x(2);
    let cold = match args[3].as_str() {
        "1" => true,
        "0" => false,
        _ => panic!("unknown start"),
    };
    assert!(start > 50. && x(1) > 50. && x(2) > 50.);
    let mut pre = Window::new(start - 40., start);
    let mut up = Window::new(start, fall);
    let mut load = Window::new(fall - 40., fall);
    let mut down = Window::new(fall, end);
    let mut finish = Window::new(end - 40., end);
    let mut across = Window::new(start - 40., end);
    let mut input = BufReader::with_capacity(262144, File::open("trace.raw").unwrap());
    let n = read_header(&mut input);
    let mut prev = frame(&mut input);
    assert!(prev.us >= 0. && prev.us < 0.1);
    let mut largest = 0.0f64;
    let (mut startup_peak, mut startup_time, mut at_bound, mut recrossings, mut first_dip) =
        (prev.out, prev.us, None, 0u32, None);
    if cold {
        assert_eq!(start, 5420.);
    }
    let (mut v10, mut v90, mut v475, mut pg_half) = (None, None, None, None);
    let (mut peak, mut retreat, mut min_after, mut max_current) =
        (prev.out, 0.0f64, f64::INFINITY, prev.source);
    for _ in 1..n {
        let point = frame(&mut input);
        assert!(point.us >= prev.us);
        largest = largest.max(point.us - prev.us);
        if cold {
            // Apply the same 5.1 ms evaluation limit to all cold trials.
            // Later fixed current is not meaningful for a rail that never rose.
            if prev.us < 5100. && point.us >= 5100. {
                at_bound = Some(lerp(prev.out, point.out, prev.fraction(point, 5100.)));
            }
            if point.us <= 5100. {
                max_current = max_current.max(point.source);
                if point.out > startup_peak {
                    startup_peak = point.out;
                    startup_time = point.us;
                }
                if prev.out >= 4.75 && point.out < 4.75 {
                    recrossings += 1;
                    first_dip.get_or_insert(point.us);
                }
                for (level, slot) in [(0.5, &mut v10), (4.5, &mut v90), (4.75, &mut v475)] {
                    if slot.is_none() && prev.out < level && point.out >= level {
                        *slot = Some(prev.crossing(point, level))
                    }
                }
                if v475.is_none() {
                    peak = peak.max(point.out);
                    retreat = retreat.max(peak - point.out)
                } else {
                    min_after = min_after.min(point.out)
                }
                if v90.is_some() && pg_half.is_none() && point.pg > point.out * 0.5 {
                    pg_half = Some(point.us)
                }
            }
        }
        if point.us >= start - 40. {
            for w in [
                &mut pre,
                &mut up,
                &mut load,
                &mut down,
                &mut finish,
                &mut across,
            ] {
                w.observe(prev, point)
            }
        }
        prev = point;
    }
    assert!(input.fill_buf().unwrap().is_empty());
    assert!((prev.us - end).abs() < 1e-5);
    assert!(largest < 0.25);
    let _ = (up.mean(), down.mean(), across.mean());
    let summary = [
        prev.us,
        largest * 1000.,
        pre.mean(),
        pre.ripple_mv(),
        up.min,
        up.max,
        up.tmin - start,
        load.mean(),
        load.ripple_mv(),
        down.min,
        down.max,
        down.tmax - fall,
        finish.mean(),
        finish.ripple_mv(),
        1000. * (pre.mean() - up.min),
        1000. * (down.max - load.mean()),
        across.min_bus,
        across.max_i,
        across.min_pg,
        f64::from(load.edges) / load.width,
        across.min,
        across.max,
    ]
    .map(|v| format!("{v:.7}"))
    .join(",");
    let mut boot = String::new();
    for v in [
        v10,
        v90,
        v475,
        v10.zip(v90).map(|(a, b)| b - a),
        cold.then_some(retreat * 1000.),
        v475.map(|_| min_after),
        pg_half,
        cold.then_some(max_current),
        cold.then_some(startup_peak),
        cold.then_some(startup_time),
        at_bound,
        cold.then_some(f64::from(recrossings)),
        first_dip,
    ] {
        boot.push(',');
        if let Some(m) = v {
            boot.push_str(&format!("{m:.7}"))
        }
    }
    let nominal = across.min >= 4.75 && across.max <= 5.25;
    let row = if cold && !matches!(at_bound, Some(v) if (4.75..=5.25).contains(&v)) {
        format!(
            "{n},{:.7},{:.7}{}unusable{boot}",
            prev.us,
            largest * 1000.,
            ",".repeat(21)
        )
    } else {
        format!("{n},{summary},{nominal}{boot}")
    };
    assert_eq!(row.split(',').count(), COLUMNS.split(',').count());
    println!("{row}");
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(t: f64, v: f64) -> Sample {
        Sample {
            us: t,
            out: v,
            bus: 9.,
            pg: v,
            source: 0.1,
            sw: 0.,
        }
    }
    #[test]
    fn time_weighting_is_not_an_arithmetic_mean() {
        let mut w = Window::new(1., 7.);
        let row = [
            input(0., 4.),
            input(0.2, 4.1),
            input(0.3, 4.15),
            input(2., 5.),
            input(8., 5.),
        ];
        for pair in row.windows(2) {
            w.observe(pair[0], pair[1])
        }
        assert!((w.mean() - (4.75 + 5. * 5.) / 6.).abs() < 1e-8);
        assert_eq!((w.min, w.max), (4.5, 5.));
        assert_eq!(w.ripple_mv(), 500.);
    }
    #[test]
    fn crossing_and_boundaries_use_interpolation() {
        let low = input(0., 4.);
        let high = input(10., 5.);
        assert_eq!(low.crossing(high, 4.75), 7.5);
        let mut w = Window::new(2., 7.);
        w.observe(low, high);
        assert!((w.mean() - 4.45).abs() < 1e-8);
        assert_eq!((w.min, w.max), (4.2, 4.7));
    }
    #[test]
    #[should_panic(expected = "missing samples")]
    fn an_interrupted_interval_is_never_accepted() {
        let mut w = Window::new(1., 8.);
        w.observe(input(0., 5.), input(5., 5.));
        w.mean();
    }
}
