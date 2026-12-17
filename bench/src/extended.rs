//! Additional analogue screens on the existing B1 deck. No new loads,
//! external inputs, connector settings, firmware or electrical outputs.
use super::*;
const CAPS: [f64; 31] = [
    0.2, 0.5, 1., 2., 3., 4., 4.25, 4.5, 4.75, 5., 5.25, 5.5, 5.75, 6., 6.5, 7., 7.25, 7.5, 7.75,
    8., 8.25, 8.5, 8.75, 9., 9.5, 10., 12., 15., 20., 33., 47.,
];
fn settings(cap: f64, index: usize) -> Config {
    if index == 64 {
        return Config {
            cap,
            ..Config::default()
        };
    }
    let s = |k| {
        if index & (1usize << k) != 0usize {
            1.
        } else {
            -1.
        }
    };
    // Six independent low/high choices plus one nominal fixture. The two
    // ADC references are complementary in this sensitivity experiment.
    Config {
        cap,
        pos: 12. + 0.35 * s(0),
        neg: 12. + 0.35 * s(1),
        ron: 28. + 20. * s(2),
        load: 1. + 0.001 * s(3),
        ve: 3.3 + 0.1 * s(4),
        vs: 3.3 - 0.1 * s(4),
        temp: if s(5) > 0. { 65 } else { 0 },
        delay: if s(5) > 0. { 2. } else { 0.7 },
        ..Config::default()
    }
}

fn window(trace: &[Vec<f64>], index: usize, volts: f64) -> (bool, i32) {
    let mut margin = i32::MAX;
    for n in 2..=8 {
        let start = 1000. * f64::from(n);
        let mut rows = trace[trace.partition_point(|q| q[0] * 1e6 < start - 10.)..].iter();
        let Some(t) = rows.find(|q| q[5 + index] > 1.6).map(|q| q[0] * 1e6) else {
            return (false, -99999);
        };
        if !(start..start + 26.).contains(&t) {
            return (false, -99999);
        }
        let nominal = if (4..=6).contains(&n) { 6000 } else { 9000 };
        for k in 42..=54 {
            let read = calibrated(nearest(trace, t + 0.5 * f64::from(k))[3 + index], volts);
            margin = margin.min(1000 - (read - nominal).abs());
        }
    }
    (margin >= 0, margin)
}
// Per-waveform joint screen. Use the same digitizer polarity as the
// static tolerance study. For fixed code, inversion is monotone in each
// reference, so the two opposite corners give both bounds.
fn sampled_margin(trace: &[Vec<f64>], index: usize, volts: f64) -> [i32; 4] {
    let bias = (volts * 1000.).round() as u16;
    let mut margins = [i32::MAX; 4];
    let mut include = |time: f64, center: i32| {
        let analog = nearest(trace, time)[index + 3];
        for droop in [0, 20] {
            let actual = bias - droop;
            for sense in [-1, 1] {
                let code = ((analog * 1000. + 2. * f64::from(sense)) * 4095. / f64::from(actual))
                    .round() as i32;
                for ((err, fixed), worst) in [(4, true), (4, false), (8, false), (16, false)]
                    .into_iter()
                    .zip(&mut margins)
                {
                    let (a, b) = if fixed {
                        (3300, 3300)
                    } else if sense > 0 {
                        (actual + 5, bias - 5)
                    } else {
                        (actual - 5, bias + 5)
                    };
                    let read = cp_mv((code + err * sense).clamp(0, 4095) as u16, a, b);
                    let headroom = read.map_or(-99999, |v| 1000 - (v - center).abs());
                    *worst = (*worst).min(headroom);
                }
            }
        }
    };
    if index == 0 {
        include(160., 12000);
        include(9590., 12000);
    }
    include(730., 9000);
    for n in 2..=8 {
        let start = 1000. * f64::from(n);
        let mut rows = trace[trace.partition_point(|q| q[0] * 1e6 < start - 10.)..].iter();
        let Some(t) = rows.find(|q| q[5 + index] > 1.6).map(|q| q[0] * 1e6) else {
            return [-99999; 4];
        };
        if !(start..start + 26.).contains(&t) {
            return [-99999; 4];
        }
        for half in -6..=6 {
            let error = f64::from(half) * 0.5;
            include(
                t + 24. + error,
                if (4..=6).contains(&n) { 6000 } else { 9000 },
            );
            include(t + 144. + error, -12000);
        }
    }
    margins
}

// CEXT is an aggregate shunt-equivalent sensitivity parameter. It is
// neither the raw module capacitor nor a certified harness limit. After
// separation each endpoint retains its portion. Vary where it remains.
const TOTALS: [f64; CAPS.len()] = CAPS;
const EV_SHARES: [u8; 6] = [1, 10, 25, 75, 90, 99];
fn point(dir: &Sandbox, n: usize, distributed: bool) -> R<String> {
    let cap = if distributed {
        TOTALS[(n / 65) % TOTALS.len()]
    } else {
        CAPS[n / 65]
    };
    let profile = n % 65;
    let params = settings(cap, profile);
    let mut deck = params.render();
    let mut prefix = String::new();
    if distributed {
        let ev = EV_SHARES[n / (65 * TOTALS.len())];
        let se = 100 - ev;
        assert_eq!(deck.matches("{CEXT*0.5}").count(), 2);
        deck = deck
            .replace(
                "Cwire1 S_CP 0 {CEXT*0.5}",
                &format!("Cwire1 S_CP 0 {{CEXT*{se}/100}}"),
            )
            .replace(
                "Cwire2 E_CP 0 {CEXT*0.5}",
                &format!("Cwire2 E_CP 0 {{CEXT*{ev}/100}}"),
            );
        assert!(!deck.contains("{CEXT*0.5}"));
        prefix = format!("{ev},");
    }
    let trace = dir.run(&deck, 11)?;
    if trace.last().ok_or("empty analogue trace")?[0] < 0.009599 {
        return Err("partial analogue trace".into());
    }
    let a = measure(&trace, 0, params.vs);
    let b = measure(&trace, 1, params.ve);
    let (wa, ma) = window(&trace, 0, params.vs);
    let (wb, mb) = window(&trace, 1, params.ve);
    let stable = a.ok && b.ok;
    let idle = a.recovers && b.recovers;
    let window_ok = wa && wb;
    let fall = trace
        .iter()
        .find(|q| q[0] >= 0.0084 && q[6] < 1.6)
        .map(|q| format!("{:.2}", q[0] * 1e6 - 8400.))
        .unwrap_or_default();
    let ok = stable && idle && window_ok;
    let mut m = sampled_margin(&trace, 0, params.vs);
    for (v, w) in m.iter_mut().zip(sampled_margin(&trace, 1, params.ve)) {
        *v = (*v).min(w);
    }
    let [fixed, a4, a8, a16] = m;
    Ok(format!("{prefix}{cap},{profile},{:.2},{:.2},{:.0},{:.3},{:.1},{:.1},{},{:.1},{stable},{idle},{window_ok},{ma},{mb},{fall},{ok},{fixed},{a4},{a8},{a16}\n",
        params.pos,params.neg,params.ron,params.load,params.ve,params.vs,params.temp,params.delay))
}
pub(crate) fn check(out: &Path, distributed: bool) -> R<()> {
    let mut table=String::from("cap_nF,corner,pos_V,neg_V,driver_ohm,load_scale,ev_ref_V,se_ref_V,temp_C,edge_scale,dc_and_pwm,returned_by_1190us,all_21_to_27us,SECC_window_margin_mV,EVCC_window_margin_mV,first_low_us_after_disconnect,within_all,fixed4_margin_mV,pm5_adc4_margin_mV,pm5_adc8_margin_mV,pm5_adc16_margin_mV\n");
    let samples = if distributed {
        table.insert_str(0, "ev_retained_pct,");
        TOTALS.len() * EV_SHARES.len() * 65
    } else {
        CAPS.len() * 65
    };
    let count = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let mut workers = vec![];
    for i in 0..count {
        let s = Sandbox::create()?;
        workers.push(std::thread::spawn(move || {
            let mut rows = vec![];
            for k in (i..samples).step_by(count) {
                let row =
                    point(&s, k, distributed).map_err(|e| format!("analogue fixture {k}: {e}"))?;
                rows.push((k, row));
                if i == 0 && k.is_multiple_of(100) {
                    eprintln!("Extended CP screen {k}/{samples}");
                }
            }
            Ok::<_, String>(rows)
        }));
    }
    let mut rows = vec![];
    for h in workers {
        rows.extend(h.join().map_err(|_| "SPICE worker stopped")??);
    }
    rows.sort_by_key(|v| v.0);
    assert_eq!(rows.len(), samples);
    for (ix, (n, row)) in rows.into_iter().enumerate() {
        assert_eq!(ix, n);
        table.push_str(&row);
    }
    fs::write(
        out.join(if distributed {
            "cp-distribution.csv"
        } else {
            "cp-extended.csv"
        }),
        table,
    )?;
    println!("Extended CP screen: {samples} paired waveforms");
    Ok(())
}

#[test]
fn study_grid_includes_both_original_rail_controls() {
    let a = settings(2., 36);
    let b = settings(2., 27);
    assert_eq!((a.pos, b.pos, a.temp, b.temp), (11.65, 12.35, 65, 0));
    assert_eq!(settings(2., 64).render(), Config::default().render());
    assert!(CAPS.windows(2).all(|m| m[0] < m[1]));
}
