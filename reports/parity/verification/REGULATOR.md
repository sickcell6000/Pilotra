# 5 V regulator load steps and cold start

[Interactive charts](../../../output/Pilot-Power.html) · [Overall supply](POWER.md) · [Connector current sharing](CONTACTS.md) · [How to rerun in Rust](../../../verify/power/README.md)

**Hold off on prototype fabrication.** Load steps at nominal voltage have reproducible numeric results. Cold start is sensitive to solver conditions. These results still cannot guarantee the actual startup waveform, current and long-term load at the host pins.

## How far this run got

The [SNVMC56 PSpice model](https://www.ti.com/lit/zip/SNVMC56) listed in the [Texas Instruments TPSM53604 product information](https://www.ti.com/product/TPSM53604#design-tools-simulation) is used. Rust checks the specified files, handles compatibility syntax and sets up fixed calculation conditions. Computation uses ngspice 42 in PSpice compatibility mode with KLU and second-order Gear. The vendor has not verified this conversion, and it was not compared against the native PSpice solver. The third-party model and raw waveforms are not included with the project.

- All [33 cases](regulator/trace-index.csv) completed to the specified time point, with 34,365,325 time points in total. This only means the solves finished. They are 18 nominal conditions plus 5 extra solver comparisons, 2 datasheet scenarios and 8 startup conditions. An independent analysis compares 421 fields; in each field's original unit the maximum numeric difference is below 0.00000005. The [per-interval minimum, maximum and time-weighted average](regulator/bands.csv) is kept, with 17,280 segments; raw maxima and crossing times are computed directly from the raw data. Times are meaningful only within their own case.
- There are also [15 early trial calculations](regulator/exploration.csv): 9 with timestep too small, 3 timed out and 3 completed. All were used to choose numeric conditions and are excluded from the 33 cases and their summaries. Formal cases where startup did not reach the threshold are kept.
- 9 V is approximated by a constant voltage source, 80 mΩ series resistance, 76.172 µF equivalent input capacitance and 12 mΩ series resistance. This is not a complete model of the USB-C power contract, protection devices, cable parasitics or specific fitted parts. The 5 V on the output side is the regulator node. The CM4, PLC, operating system or actual pin timing are not treated as known load curves. No real vehicle, high voltage or real charging was simulated.
- [TI datasheet figure 8-4](https://www.ti.com/lit/ds/symlink/tpsm53604.pdf#page=22) is 24 V input, 5 V output, two 47 µF, 1 A to 3 A at 1 A/µs. With similar boundaries, [two scale comparisons](regulator/reference.csv) assume 5 mΩ output ESR; at 94 µF and a derated 67.962 µF, the model dips by about 128.7 and 137.9 mV and overshoots by about 127.1 and 136.0 mV. These two sets are not treated as the B1 operating voltage, proof of waveform agreement or a measured calibration.

## 1. After startup

[18 load sets](regulator/cases.csv) are preset at 5 V in steady-state mode. The first 140 µs are excluded. At 180 µs the load ramps from 1.15 A to 2.35 or 2.70 A, returns starting at 340 µs, each at 1 A/µs, and ends at 500 µs. Effective output capacitance takes 67.962, 101.943 and 118.3044 µF, with series resistance of 5, 25 and 50 mΩ each.

| Metric | Range over 18 sets |
| --- | ---: |
| Minimum regulator node voltage | 4.91372-4.94934 V |
| Maximum regulator node voltage | 5.09071-5.12672 V |
| Dip on load increase relative to the preceding 40 µs average | 74.847-109.296 mV |
| Overshoot on load release relative to the preceding 40 µs average | 71.838-108.213 mV |
| From load increase to minimum | 9.286-17.000 µs |
| From load release to maximum | 9.150-16.852 µs |

The [solver condition comparison](regulator/solver.csv) fixes 101.943 µF, 25 mΩ and 1.15→2.35→1.15 A, including a3 from the original matrix. It has 6 sets, varying maximum timestep, convergence tolerance, small parasitic capacitance and conduction conditions. The minimum is 4.94544-4.94567 V and the maximum 5.09462-5.09477 V. This numeric consistency cannot be applied to startup.

## 2. Starting from zero

The [8 startups](regulator/cold.csv) all use 101.943 µF and 25 mΩ with the normal soft-start model. The supply ramps linearly to 9 V from 10 to 510 µs. Comparison runs up to 5,100 µs, when coldA/B have not yet applied the subsequent constant-current load. In the table below, both the first and last crossings are upward through 4.75 V. Times are counted from the start of the simulation. [Per-dip data](regulator/dips.csv) and [per-set durations](regulator/settles.csv) are kept separately.

| Case | Startup test load | First → last upward crossing, µs | Dips | Cumulative dip time, µs | V at 5.1 ms |
| --- | --- | ---: | ---: | ---: | ---: |
| coldA | No added host load | Not reached | N/A | N/A | 3.613 |
| coldB | Same as A, different solver settings | 4,118.65 → 4,136.83 | 4 | 16.23 | 5.090 |
| coldC | No added host load | 4,117.30 → 4,135.40 | 4 | 16.45 | 5.093 |
| coldD | 100 Ω | 4,121.00 → 4,143.21 | 6 | 17.12 | 5.083 |
| coldE | 10 Ω | 4,131.29 → 4,163.28 | 16 | 20.47 | 5.076 |
| coldF | 10 Ω | 4,131.75 → 4,164.01 | 16 | 19.84 | 5.046 |
| coldG | 4.35 Ω | 4,169.51 → 4,183.68 | 20 | 6.84 | 5.008 |
| coldH | 10 Ω | 4,132.03 → 4,163.76 | 15 | 20.02 | 5.046 |

coldA and coldB have the same circuit and the same 35 ns maximum timestep, with xtrtol of 4 and 2 respectively. A's maximum is only 3.64022 V. After 5.1 ms the forced constant-current load produces non-physical results, so that segment is not used for judgment. B to H fall back below the threshold after their first upward crossing 81 times in total. The longest single dip is about 4.44 µs, and from the first crossing to final recovery takes about 14.17-32.26 µs. After each case's last upward crossing there is still a stable interval of about 916-965 µs until the end of observation.

[Page 26 of the CM4 datasheet](https://pip-assets.raspberrypi.com/categories/634-raspberry-pi-compute-module-4/documents/RP-008168-DS-4-cm4-datasheet.pdf?disposition=inline#page=26) requires +5 V to rise monotonically to 4.75 V and stay above it during operation. Switching ripple, actual measurement bandwidth, host load start time and input filtering affect the interpretation. Screening directly on the instantaneous regulator output, this data cannot prove the requirement is met. It is not asserted from this that the sample board will necessarily fail to start.

Also recorded is the sample point where the model output is already above 4.5 V and PG first exceeds half the instantaneous output. Seven sets never fall below 4.75 V again after this time. This criterion is for diagnosis only and is not equivalent to a vendor guarantee for PG or host startup control. The netlist cannot prove that PG directly controls the CM4. Until physical board terminal data is available, this remains to be confirmed.

## 3. Load steps and contact drops together

[432 conditions](regulator/cross.csv) map effective output capacitance, ESR and low/high load to the matrix above. Each set takes two boards, two directions and 6 contact resistances. Each row compares the [original capacitance budget](power/capacitor-steps.csv) with the [steady-state estimate after the step ends](contacts/endpoints.csv). The latter recalculates the six 5 V contacts and 51 ground contacts. The model uses 50 °C copper resistance and a 0.17 Ω supply loop, with 8.55 V and negative deviation for load increase and 9.45 V and positive deviation for load release.

For load increase, the dip of the 9 V switching model is subtracted from "final steady-state host voltage − 4.75 V". For load release, the overshoot is subtracted from "5.25 V − final steady-state host voltage". A positive number means this formula still has margin. A negative number means the two combined assumptions need re-verification. Using both the worst steady-state deviation and the model waveform may double count part of the ripple. On the other hand, line inductance and the real load are not included, and without measurement it cannot be regarded as a worst-case bound.

| Equal resistance per contact assumed | Minimum margin, increase to 2.35 A | Minimum margin, increase to 2.70 A | Minimum margin, release to 1.15 A | Negative-margin rows at this resistance |
| ---: | ---: | ---: | ---: | ---: |
| 0 mΩ | 43.39 mV | 20.67 mV | 13.36 mV | 0/72 |
| 10 mΩ | 39.01 mV | 15.63 mV | 15.47 mV | 0/72 |
| 20 mΩ | 34.67 mV | 10.64 mV | 17.55 mV | 0/72 |
| 30 mΩ | 30.35 mV | 5.66 mV | 19.63 mV | 0/72 |
| 60 mΩ | 17.40 mV | −9.25 mV | 25.87 mV | 8/72 |
| 90 mΩ | 4.45 mV | −24.15 mV | 32.11 mV | 18/72 |

Each board has 13 negative rows, all for load increase to 2.70 A. The same load, capacitance and contact assumptions share a model, so the conditions carry no statistical weight. On load release, line drop reduces the risk at the upper limit, but on load increase the risk at the lower limit rises. The table checks voltage only; 2.35 A and 2.70 A also raise [contact current concerns](CONTACTS.md). The single-contact current column of the release rows represents the state **after** release and cannot be used to judge the whole transition.

## 4. Follow-up work

- **Basis from vendors**: actual PLC peak from [M03](../vendors/01-module.md), complete capacitor part numbers and lots from [A03](../vendors/04-assembly.md), stackup and copper thickness from [P01](../vendors/03-board.md), contact suitability and measurement basis from [C01-C04](../vendors/05-host.md).
- **Internal decisions**: approve the actual host and USB-C supply envelope, obtain a comparison with a native solver or the regulator evaluation board, and find the cause of the cold start differences. Decide whether to revise only after verifying the equivalent capacitance, feedback and parasitic assumptions. The design cannot be released on the strength of an assembler's quote.
- **First-article measurements**: on a low-voltage test bench, measure both boards' power contract, PLC and host sequencing, cold start and power-loss recovery at the regulator and host pins, contact current distribution and temperature rise. Record load, bandwidth, measurement reference points and environment. Passing low-voltage verification does not include permission for real-vehicle or high-voltage use.
