# USB-C power and thermal margin

[Back to the five reviews](../../../PARITY.md) · [Contact current sharing](CONTACTS.md) · [Regulator model](REGULATOR.md) · [Interactive charts](../../../output/Pilot-Power.html) · [Supply model](../../../bench/src/power/study.rs) · [Tolerance and capacitance model](../../../bench/src/power/reserve.rs)

**Conclusion: power still awaits engineering review.** PCB and PCBA process inquiries can go ahead. The existing results are insufficient to confirm that the specified supply, cable and module combination can cold start, run continuously or recover from undervoltage on the real board.

## 1. Negotiation and static conditions

Each board uses one USB-C PD fixed 9 V/3 A source. The vendor [Raspberry Pi 27 W USB-C power supply](https://www.raspberrypi.com/products/27w-power-supply/) publicly lists this level and is listed only as a candidate. No specific Taiwan plug version, supply or actual contract was tested. Plain USB 5 V is not within the operating assumptions of this revision.

- The [netlist review of both boards](board/static-supply.csv) checks the connections of four voltage dividers and the CM4 power contacts. [Infineon CYPD3176 tables 2-4](https://www.infineon.com/assets/row/public/documents/30/49/infineon-cypd3176-24lqxq-datasheet-en.pdf) are the basis for the static judgment.
- The [divider tolerance](power/pd-tolerance.csv) has 405 sets. All 243 sets with extra offset limited to ±50 mV stay within the target range. The other offsets are sensitivity probes; there is no measured disturbance probability.
- The [contract conditions](power/pd-conditions.csv) cross 1,152 combinations of source information, accept, ready and voltage report. 18 match the project combination and 1,134 are blocked. This is a logic table; no PD chip is driven.
- The [undervoltage comparison](power/sag.csv) has 585 sets: none enable at 5 V and all reach the enable condition at 8.55 V. During the sag 235 sets stay enabled, and with their respective recovery voltages 430 sets enable. Only the comparator and assumed hysteresis are simulated; real power loss, supply retry, storage or restart are not included.
- The [CM4 datasheet](https://pip-assets.raspberrypi.com/categories/634-raspberry-pi-compute-module-4/documents/RP-008168-DS-4-cm4-datasheet.pdf) lists the 4.75-5.25 V range for 5 V, the rise requirements and the 3.3 V output load. The two 3.3 V contacts together must not exceed 600 mA and each must not exceed 300 mA. Of the [220 sharing assumptions](power/pin-sharing.csv), 198 meet the total, but 89 of them have one contact over the limit. No particular sharing ratio is assumed to actually occur.

## 2. Steady state and inrush

The [DC sweep](power/dc-grid.csv) is summarized into 84 rows by board, load and loop equivalent resistance. Each row's 144 combinations cover 8.55, 9.00 and 9.45 V, three regulator offsets, two PLC consumptions, four temperatures and two peripheral conditions. The static equivalent circuit takes the stable high-voltage solution of the load line and substitutes it back into the model to check the residual. The project's screening values for input and host load are both 2.7 A, considered separately from the supply's 3 A rating. Failure columns can overlap.

| Condition | EVCC | SECC |
| --- | ---: | ---: |
| All conditions | 6,048 | 6,048 |
| Meets the model | 4,968 | 4,832 |
| No stable high-voltage solution | 24 | 64 |
| Solved but at least one item out of range | 1,056 | 1,152 |
| Sampled combinations with host at most 2.35 A and loop at most 0.17 Ω | 1,728/1,728 | 1,728/1,728 |
| Lowest host voltage in this subset | 4.88134 V | 4.88132 V |
| Highest input current in this subset | 1.98413 A | 2.27054 A |

All 88 sets without a stable high-voltage solution fall under the stress condition of host 3.3 A and loop 0.85 Ω. The load model is not the peak envelope of a specific CM4, and the subset results cannot be used directly as a production specification. The model basis for host current, peripheral current and board copper impedance is in the [geometry transfer values](../../../bench/geometry/dc-transfer.csv).

The [netlist statistics](board/capacitance.csv) separate connector-side capacitance from post-switch capacitance. With capacitor charging current approximated as C × ΔV ÷ Δt plus the background load, a uniform-ramp estimate is made for [1,008 conditions](power/inrush.csv). 760 sets do not exceed 3 A. This is an equivalent average; real instantaneous peaks may still be higher.

| Uniform rise from 0 V, assuming 0.5 ms and 0.5 A background | EVCC | SECC |
| --- | ---: | ---: |
| Nominal total capacitance after switching | 118.7 µF | 128.1 µF |
| 9 V, nominal capacitance | 2.6366 A | 2.8058 A |
| 9.45 V, 120% of nominal capacitance | 3.1921 A | 3.4053 A |

## 3. Bias and load steps

The recommended operating conditions and 5 V output table in the [TI TPSM53604 datasheet](https://www.ti.com/lit/ds/symlink/tpsm53604.pdf) are the screening basis: at least 20 µF of input ceramic capacitance, and 35 µF of effective capacitance for comparison on the 5 V output. The datasheet design conditions must be applied back to the actual components and layout.

| Target | 25 °C typical estimate | Minimum in this sensitivity run | Meets comparison value |
| --- | ---: | ---: | ---: |
| 9 V input, C8, C46 | 19.4480 µF | 13.3743 µF | 75/270 |
| 9 V input, plus C49 | 29.1720 µF | 20.0615 µF | 270/270 |
| 5 V output, C9, C47 | 67.9620 µF | 46.3739 µF | 270/270 |
| 5 V output, plus C48 | 101.9430 µF | 69.5608 µF | 270/270 |
| 5 V output, also counting C11 | 118.3044 µF | 81.9804 µF | 270/270 |

- The [geometric distance](board/capacitor-location.csv) is the minimum distance between same-net pad centers. The two nearest input capacitors are 1.925 mm each and the third is 4.484 mm. The last output capacitor is 30.453 mm away. Straight-line distance cannot prove high-frequency equivalence, and adding all capacitors directly is optimistic. The last row counts only four MLCCs totaling a nominal 163 µF.
- The [calculation data](power/capacitor-bias.csv) contains 1,350 sensitivity sets, multiplying the respective one-dimensional bias and temperature curves, broken down by 90%, 100% and 110% initial coefficients, 90% or 100% extra retention, and ±2 percentage point curve perturbations. These coefficients are analysis assumptions; no joint tolerance guarantee from the vendor was obtained. The three input capacitors together exceed the requirement by as little as 0.0615 µF, which is not enough to declare robustness.
- The [19 chart read points](power/cap-samples.csv) were sampled from PDF curves and cross-checked against page images, with a maximum difference of 0.202 percentage points. [Page 2 of the 47 µF reference curve](https://mm.digikey.com/Volume0/opasdata/d220001/medias/docus/4378/EMK325ABJ476KMHP_SS.pdf) and [page 2 of the 22 µF reference curve](https://robu-prod-media.s3.ap-south-1.amazonaws.com/uploads/2024/06/2047485.pdf) are typical data for the BOM part numbers. Before ordering, the actual manufacturer's full part number and lot must be checked. [Taiyo Yuden 47 µF comparison](https://ds.yuden.co.jp/TYCOMPAS/or/detail?pn=MCASE32MAB5476KPNDT1&u=M) · [22 µF comparison](https://ds.yuden.co.jp/TYCOMPAS/or/detail?pn=MCAST32MSB7226KPNA01&u=M). Automatic part substitution is not authorized.
- The [step calculation](power/load-step.csv) contains 576 scenarios with the regulator not yet compensating, 178 of which are within the voltage range. Short-term voltage deviation is estimated with ΔI × ESR plus ΔI × Δt ÷ C. 32 ngspice comparisons differ by at most 0.000317 mV, verifying only the simplified capacitor model.
- Among the [72 sets using effective capacitance](power/capacitor-steps.csv), for the EV side 1.15→2.35 A with an assumed ESR of 25 mΩ, the estimated time sustained by capacitance alone is 6.22-10.83 µs, depending on which capacitors are included. This simplified calculation has no regulator response. Results using the vendor switching model are in the next section.

## 4. Host contacts and regulator

- [Contacts and return](CONTACTS.md) checks current sharing across six 5 V, two 3.3 V and 51 ground terminals. Even with equal sharing across six contacts, 2.35 A exceeds the connector's public 0.3 A screening value; actual load, terminal resistance and acceptance data for the specific conditions still need confirming.
- In the [33 switching model analyses](REGULATOR.md), the regulator output for 18 nominal load step conditions lies between 4.914 and 5.127 V. Of eight cold start conditions, one does not reach 4.75 V and the other seven show a short dip after crossing it. Comparing DC and transients over 432 conditions, 26 have negative voltage margin. Model compatibility still needs checking. Actual load, line inductance, protection devices, startup sequence and contact temperature rise are not verified.

## 5. Temperature rise and follow-up acceptance testing

The [temperature sensitivity](power/thermal.csv) estimates junction temperature as ambient plus loss times equivalent thermal resistance. 396 of 448 sets are below this run's 125 °C screening line. At 2.35 A, 65 °C and 88% efficiency, for example, the estimate is 96.866 °C at 19.5 K/W and 130.366 °C at 40 K/W. The former is a datasheet reference condition and cannot be taken as the measured thermal resistance of these two boards. This calculation excludes the enclosure, mutual heating from the adjacent CM4 and PLC, and mechanical heat sinking.

**Internal work before board fabrication**: rerun the worst-case load using the module supplier's peak and actual capacitance data, the board house's copper thickness and the planned enclosure conditions. Confirm the supply model, cable, continuous and peak load envelope, and have the circuit designer decide whether to revise. **After the sample board**: additionally measure startup, surges, undervoltage recovery, continuous supply, per-pin current and temperature rise on a low-voltage test bench. Stays HOLD until measurements are obtained.
