//! Offline CP model. No GPIO, network, or actuator interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    B,
    C,
}
impl Load {
    pub fn window(self) -> (f64, f64) {
        match self {
            Self::B => (8., 10.),
            Self::C => (5., 7.),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Circuit {
    pub supply: f64,
    pub source: f64,
    pub base: f64,
    pub extra: f64,
    pub diode: f64,
}
pub const NOMINAL: Circuit = Circuit {
    supply: 12.,
    source: 1000.,
    base: 2740.,
    extra: 1300.,
    diode: 0.7,
};

impl Circuit {
    // Time in us, capacitance in nF. Start from the settled negative plateau.
    // Piecewise exact RC solution for a fixed drop diode and ideal step.
    pub fn rising(self, load: Load, nf: f64, us: f64) -> f64 {
        let s = self.supply;
        let tau0 = self.source * nf * 1e-3;
        let on = tau0 * (2. * s / (s - self.diode)).ln();
        if us <= on {
            return s - 2. * s * (-us / tau0).exp();
        }
        let r = match load {
            Load::B => self.base,
            Load::C => 1. / (1. / self.base + 1. / self.extra),
        };
        let k = r / (r + self.source);
        self.diode + (s - self.diode) * k * (1. - (-(us - on) / (tau0 * k)).exp())
    }
}
pub fn sweep(load: Load, nf: f64, us: f64) -> (usize, f64, f64, usize) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut miss = 0;
    let count = if load == Load::B { 16 } else { 32 };
    for mask in 0..count {
        let sign = |bit: usize| if mask & (1usize << bit) == 0 { -1. } else { 1. };
        let c = Circuit {
            supply: 12. + 0.4 * sign(0),
            source: 1000. * (1. + 0.01 * sign(1)),
            base: 2740. * (1. + 0.01 * sign(2)),
            diode: 0.7 + 0.15 * sign(3),
            extra: 1300. * (1. + 0.01 * sign(4)),
        };
        let v = c.rising(load, nf, us);
        min = min.min(v);
        max = max.max(v);
        let (lo, hi) = load.window();
        if v < lo || v > hi {
            miss += 1
        }
    }
    (count, min, max, miss)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starts_low() {
        assert_eq!(NOMINAL.rising(Load::B, 2., 0.), -12.)
    }
    #[test]
    fn before_diode() {
        assert_eq!(
            NOMINAL.rising(Load::B, 2., 1.),
            NOMINAL.rising(Load::C, 2., 1.)
        )
    }
    #[test]
    fn settled() {
        for (state, r) in [(Load::B, 2740.), (Load::C, 2740. * 1300. / 4040.)] {
            let dc = (12. * r + 700.) / (r + 1000.);
            assert!((NOMINAL.rising(state, 2., 50.) - dc).abs() < 1e-9);
        }
    }
    #[test]
    fn corners() {
        for load in [Load::B, Load::C] {
            assert_eq!(sweep(load, 2., 25.).3, 0)
        }
    }
    #[test]
    fn stress_detected() {
        assert_eq!(sweep(Load::B, 20., 25.).3, 16)
    }
    #[test]
    fn spice_reference() {
        let log = include_str!("../results/ngspice.txt");
        let weak = Circuit {
            supply: 11.6,
            source: 1010.,
            base: 2712.6,
            ..NOMINAL
        };
        for (tag, load, nf, us) in [
            ("b_high", Load::B, 2., 25.),
            ("c_high", Load::C, 2., 25.),
            ("mid_25us", Load::B, 10., 25.),
            ("weak_25us", Load::B, 10., 25.),
            ("weak_40us", Load::B, 10., 40.),
            ("heavy_25us", Load::B, 20., 25.),
            ("heavy_45us", Load::B, 20., 45.),
        ] {
            let value = log
                .lines()
                .find(|l| l.starts_with(tag))
                .unwrap()
                .split_whitespace()
                .nth(2)
                .unwrap()
                .parse::<f64>()
                .unwrap();
            let model = if tag.starts_with("weak_") {
                weak
            } else {
                NOMINAL
            };
            assert!((model.rising(load, nf, us) - value).abs() < 0.10, "{tag}");
            if tag == "weak_25us" {
                assert!(value < 8.)
            }
            if tag == "weak_40us" {
                assert!((8.0..=10.0).contains(&value))
            }
        }
    }
}
