# Pilot B1 normal DC charging communication and low-voltage prototype review

**2026-12-15 HOLD, board fabrication on hold.** The tested EV-side decisions of the public pyPLC release are reproduced in the Rust two-end pairing. You can now view the full process offline on Windows, modify the Rust code and rerun it, and ask Taiwanese vendors about feasibility. A finished board that works on its own, a device update mechanism and physical interoperability acceptance tests are not done yet.

[Per-round interaction report](reports/parity/Pilot-Parity.html) · [Sensing report timing](output/Pilot-Sampling.html) · [Power charts](output/Pilot-Power.html)

Start with [each Demo round's request and response](reports/parity/turns.csv), then compare [the action timing of DriverStop and StationStop](reports/parity/actions.csv). To estimate prototype risk, jump straight to the [five-item review](#five-item-review). The [evidence index](reports/parity/verification/README.md) lists the test methods and the scope of each judgment.

## What this round added in Rust

The default reference is [uhi22/pyPLC at b94eac9](https://github.com/uhi22/pyPLC/tree/b94eac949cf80cbb359a5b02eb33b30b16479c9e). No personally modified version and no vehicle or charger data were used. Only general DC charging, simulated external authorization, and the associated waits and protective shutdown were tested; there is no real payment, TLS certificate flow, Plug & Charge or ISO 15118-20. The EV side uses DIN SPEC 70121 as its direct reference, and ISO 15118-2 applies the same decisions as an extended comparison.

[The new entry point parity-check](model/src/bin/parity-check.rs) uses [a two-end model that actually exchanges messages](model/src/bench/session/compat.rs). EVCC and SECC each keep their own state and pass data over an in-memory link, IPv6, UDP, TCP, V2GTP and EXI. The physical conditions for SLAC and the pilot are provided by the model. All data stays local: nothing connects to a real network interface and no traffic capture that external equipment could replay is produced.

| Old difference | New tested behavior | Basis |
| --- | --- | --- |
| Order of locking and cable check | Enter pilot state C and request locking first; the cable check starts only after the lock report arrives. Baseline 2,940 and 2,970 ms. | [Original EV-side branch](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L440-L478) |
| Waiting for external authorization, charge parameters, cable check | Uses the 30 ms tick and the original polling limits. Becoming ready only on poll 120, 60 or 61 still completes. Each one shuts down when its own deadline passes. | [Per-case regression tests](model/src/bench/session/compat/regressions.rs) |
| Precharge and reporting | Compares the EV battery voltage with the charger reading; the difference must be below 10 V. Simulated voltage steps through 0, 120, 160, 200, 208, 216, 224 V. Power delivery is requested only after the virtual feedback is also established. | [EV-side precharge and waits](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L530-L615) and [virtual load](model/src/bench/hardware/clocked.rs) |
| Current demand | Keeps the difference between the 270 V, 10 A request and the 230 V simulated reading. The first current report is 0 A, and 10 A from the next round on. The virtual meter integrates independently. | [Upstream simulated measurement](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/hardwareInterface.py#L463-L500) |
| Which end requests the stop | When the EV stops on its own or reaches its target charge first, stop, welding detection and session end complete in order. When the charger reports a shutdown, the protective shutdown path is taken. The three rounds that were never received are not fabricated and do not count as a normal completion. | [Current response decision](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L657-L720) and [protective shutdown](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L767-L809) |
| Stop response delay | This version explicitly selects 1,000 ms, rounded up to 1,020 ms on the 30 ms grid. Several non-grid inputs and response deadline boundaries were tested. | [Settings check](reports/parity/verification/pyplc-settings.csv) |

**Special case in the upstream settings** The [template](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/doc/pyPlc.ini.template) has no `pre_powerdelivery_stop_delay_s`. The [reader function](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/configmodule.py#L11-L19) exits when a field is missing. Only when the field exists but is empty does it go through [the charger-side fallback for a failed conversion](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmEvse.py#L235-L243). Isolated settings tests check the missing, empty, 0, 0.25 and 1.0 second cases separately. Rust explicitly selects 1 second so that the flow completes normally; the value for real hardware still has to be decided.

### Results from actually running both ends

| Baseline case, one run per protocol | Exchanges processed | Application time | Virtual energy | Result |
| --- | ---: | ---: | ---: | --- |
| Demo: reaches the example charge level | 93 | 14.55 s | 2.741 Wh | 72 rounds of current demand, normal end |
| DriverStop: EV side requests stop | 29 | 10.71 s | 0.288 Wh | Normal end |
| StationStop: charger side requests stop | 26 | 12.54 s | 0.268 Wh | Protective shutdown, no SessionStop |
| WaitForReady: becomes ready later | 99 | 19.95 s | 2.741 Wh | Normal end |
| LastReady: ready on the last allowed poll | 328 | 226.05 s | 2.741 Wh | Normal end |
| Six wait timeouts: authorization, parameters, cable, lock, precharge, contactor closing | 7–124 each | 8.01–111.30 s | 0 Wh | Each enters protective shutdown without starting power delivery |

- The [22 baseline sets](reports/parity/sessions.csv) process 1,860 rounds and 3,720 EXI documents, with 8 normal ends and 14 expected aborts. Each set also has 520 ms of model link setup. Demo starts at 20%, adds 0.5 percentage points every 30 ms once the virtual command holds, and enters the stop decision at 98.5%. This is an accelerated scenario and cannot be used to estimate real-vehicle charging speed.
- The [3,168 timing sets](reports/parity/timing.csv) cover 144 pairings of 30–360 ms in each direction. Each protocol has 11 cases; results where both ends agree on the decisions are merged into 1,584 rows. 214,966 rounds were processed, and another 72 were still unprocessed when the timeout shutdown began. The 430,076 transmitted documents were checked against a separate C implementation.
- The [30 differing sets](reports/parity/verification/extra-feedback.csv) are an intentionally kept feedback wait. When requests take 300, 330 or 360 ms but responses only 30 ms, the simulated load is not ready yet in some cases. Compared with immediate reporting, confirming the feedback always waits an extra 30 ms. For each protocol, 12 sets take 30 ms longer overall, and another 3 sets have one fewer current-demand round, which actually shortens the total by 330 ms. Compared under the same feedback conditions, all tested states and times match. Each row in this table covers both protocols.
- The [88 non-zero measurement variations](reports/parity/measurements.csv) cover 7,440 rounds with 2,366 reported voltages that differ from the baseline; decisions and the virtual meter all behave as expected. The test sets overlap, so do not add up totals from different experiments.
- The [review of the original decisions](reports/parity/verification/pyplc-observations.csv) separately runs 27 selected EV-side functions, plus selected charger-side decisions for normal charging. The [first four charger-side stages](reports/parity/verification/station-openings.csv) were also compared against the same timing table: start-up decisions for 12,672 rounds match the model timing. Devices, connections and codecs are replaced with synthetic values; the full Python program was not started. See [function scope and differences](reports/parity/verification/README.md).
- **Still no evidence of physical release.** In all 8 baseline normal shutdowns, the last simulated voltage obtained in WeldingDetection is 230 V. That is the reading before the decay on the next tick. The subsequent session end, the simulated output going to zero or a `Released` event cannot prove that the physical voltage has dropped, that contacts have opened or that unlocking is safe. Every row keeps `physical_release=NOT_VERIFIED`.

The older [normal-check](NORMAL.md) keeps 270 more general battery, derating, power-limit and termination scenarios, including the earlier different charger-side stop order, for regression comparison. For pyPLC compatibility in this round, **parity-check** is authoritative. The two are not counted together.

### Adding sensing reports to the two-end timing

The [interactive chart](output/Pilot-Sampling.html) lets you choose the protocol, the scenario and when each end receives its reports. [sampling-check](model/src/bin/sampling-check.rs) reuses the same Rust pairing code and adds the simulator's sampling delay. This path keeps the original reference data and records the differences caused by the waits separately.

- **Wait until C is actually seen.** Originally Demo entered C at 2,940 ms and already asked for the cable check at 2,970 ms. Sweeping 50 start offsets with the same virtual observer showed that no C report had arrived by the originally planned request time. If the lock signal is also changing, wait for consecutive stable readings.
- **Stop and subsequent diagnostics are separate.** The simulated disconnect is recorded on the same tick the stop response is received. Subsequent diagnostics wait separately for the B report. A complete normal end takes 60 to 150 ms longer than the original baseline, or 210 to 270 ms longer if the lock signal changes 30 ms after C. These ranges are offline results with a basic 30 ms in each direction.
- **1,048 sets across two suites.** 416 end normally and 632 take the protective shutdown as expected. The full two-way delay table also includes these conditions. Measurement windows, serial transmission assumptions and comparisons with longer delays are in the [sampling verification record](reports/parity/verification/TIMING.md). These figures cannot be used to approve physical unlocking conditions.
- **The sensing code runs continuously from reset to shutdown.** Another 8 long time series produced 2,152 reports. In 4 of them, the return to B differed by one tick from the short-window estimate, still within the tested range. The [24 two-end pairings](reports/parity/verification/observer/duration-pairs.csv) rerun with these report times all match the selected normal cases.
- **Host scheduling included.** Of the [518,400 pairings](reports/parity/verification/observer/host-by-case.csv), 268,650 end normally and 249,750 take protection as expected. In the comparison that waits only for the EV side, 2,400 request diagnostics before the charger side has seen B. With the extended model waiting for the charger's own B, all of these can diagnose after waiting 30 ms more, without delaying the simulated disconnect. The test conditions of each suite overlap, so the numbers cannot be summed into independent acceptance counts.

## Five-item review

The table below separates what could be confirmed in-house from the evidence still needed. All numbers are results under specific models and test conditions and cannot be used to estimate product yield. See the [per-item tracking table](reports/parity/verification/decision-register.csv).

| Item | Done this round | Still missing before release |
| --- | --- | --- |
| 1 On-board PLC | Checked against vendor documents, both BOMs, roles, static power connections and synchronization conditions. Candidates are I2PLCBMN-ISP-004-T for the EV side and I2PLCBMN-ISE-004-T for the charger side. | **Ask the vendor** Actual batch, firmware, synchronization requirements in a DC environment, equivalent load, supply peaks and availability. The real PLC analog chain has not been verified. |
| 2 USB-C power and temperature rise | 9,800 of 12,096 DC conditions fit the model. Also completed: 1,008 inrush sets, 576 simplified step sets, 448 temperature sensitivity sets and 33 switching model runs. 26 of 432 margin conditions are negative. None of the 8 cold starts confirmed a monotonic rise. | **Internal and vendor** Approve the 9 V / 3 A supply and cable range, effective input capacitance, start-up, contact current capacity and cooling. The vendor must provide ratings, actual part numbers and peaks. |
| 3 CP, PP and swappable harnesses | 14,105 CP waveform sets. All original PP fixture cases match. If the inlet also presents its own coding resistor, **9 of 15 nominal conditions are judged invalid**. | **Ask the harness supplier** Board-side equivalent values, load distribution, locking and readback for the four delivered sets. Recalculate once data arrives; do not loosen the identification thresholds in advance. |
| 4 PCB, mechanics and assembly | Both original boards pass ERC, DRC and schematic-layout consistency. Assembly, silkscreen, vias, stencil, STEP and host underside were rechecked. The 200 host pads and 4 mounting holes on each board line up with the CM4IO. The original USB sweep had 4/16 corners out of range. | **Ask the board fab and assembler** Confirm stackup, TDR, filled and capped vias, pitch and first-article inspection, and the physical fit of 7 through-hole terminals. |
| 5 Software, versions and acceptance | Completed the two-end pairing above, the independent reference and reproduction on three platforms. Both roles had 10 earlier in-memory boots, plus [12 ARM64 boots with a virtual disk](reports/parity/verification/observer/reboots.csv), interrupted at half a file, before confirmation and after confirmation, then read back. Also verified 32 [virtual observations](reports/parity/verification/observer/recap.csv) and 120 [harness measurement reports](reports/parity/verification/observer/pp-recap.csv). | **Still to do internally** On-board drivers and services, full-system image, verifiable update and rollback, measurement and version sign-off. No physical equipment has been connected yet. |

### Four things that could change the design

1. **The vehicle inlet and connector cable may change presence detection.** Taking public parts as an example, the EV-side CCS1 and CCS2 inlets each have their own coding. The original B1 fixture already made assumptions about the EV-side states. If the actual inlet makes the board see an extra coding resistor, the two unplugged states and the CCS2 plugged state may all mismatch. Running the same 30 circuit solutions through virtual chip sampling and then Rust decoding still reproduces the 9 invalid conditions above. This is a conditional warning; your harness has not been measured. Get measurements of the delivered assembly first, rather than assuming failure from a single part's catalog value. [PP comparison](reports/parity/verification/sense/pp-inlets.csv)
2. **Power supply and start-up.** The heaviest simulated start-up combination may exceed 3 A. Estimated from the parts' typical curves, the two input capacitors closest to the regulator total about 19.45 µF at 9 V, below the 20 µF listed in the datasheet. Counting the third one gives about 29.17 µF, but layout parasitics and worst-case bias still need evaluation. Of the [8 cold starts](reports/parity/verification/REGULATOR.md), 1 never reached 4.75 V, and 7 dipped briefly before staying above the threshold. The same circuit behaves differently just by changing numerical settings, so a native model or physical recheck is needed. [Power evidence](reports/parity/verification/POWER.md)
3. **PLC version and synchronization conditions for DC equipment.** The vendor documents distinguish EV-side and charger-side versions; applicability in pure DC without a mains zero-crossing reference still needs a vendor answer. The nominal values of the coupling components also cannot replace the equivalent load of the whole module on CP. [Vendor module document §§12.2, 13, 15](https://chargebyte.com/assets/downloads/datasheet_plcstampmini2_rev13-2.pdf) · [Change notice §3.5](https://chargebyte.com/assets/downloads/pcn---plc-stamp-mini-2---introducing-version-004_v1.1-1601374339.pdf)
4. **Per-contact current in the host socket.** Each board has six 5 V input contacts. Screening against the [Hirose 0.3 A rating](https://www.hirose.com/en/product/p/CL0684-4033-4-51), an assumed host current of 2.35 A needs about 0.392 A per contact even with perfect sharing. The two 3.3 V output contacts also risk uneven sharing. This is a conditional warning: that current has not been measured, and there is no written derating basis for this combination yet. See the [current sharing and return model](reports/parity/verification/CONTACTS.md).

## The five sets of questions that really need outside confirmation


| Recipient | Only the relevant questions | What we need back |
| --- | --- | --- |
| chargebyte or an authorized distributor | [M01–M04](reports/parity/vendors/01-module.md) | Delivered version, synchronization applicability, port load, start-up and transmit peaks, how to obtain samples |
| Phoenix Contact Taiwan or the actual harness supplier | [H01–H04](reports/parity/vendors/02-harness.md) | Inlet, connector cable and adapter assemblies for CCS1 and CCS2 each, including identification and load measurements, mechanics and readback data |
| Bare board fabrication | [P01–P04](reports/parity/vendors/03-board.md) | Process review for both designs, available stackups, impedance commitment and coupon tests, via filling/plating and printing rules |
| PCBA assembly and component sourcing | [A01–A04](reports/parity/vendors/04-assembly.md) | First-article inspection, through-hole fit, actual purchased part numbers and substitution differences, module reflow and traceability conditions |
| [Taiwan Hirose / Hirose](https://www.hirose.com/tw/about/) or the host manufacturer | [C01–C04](reports/parity/vendors/05-host.md) | Contact ratings, mated temperature rise, allowed peaks, resistance variation and the basis for first-article measurement |

One PCBA contact can coordinate both the P and A sets. · [20-question reply form](reports/parity/vendors/vendor-reply.csv). Whether the board fab can build it and whether the complete unit works must be confirmed separately. After vendors reply, we still need to recalculate with the actual data, complete an independent review and freeze the revision. Actual boot, temperature rise, power loss, PLC, pilot and harness are verified only after low-voltage sample boards are in hand. The SECC still keeps only two low-voltage interfaces with no load connected. This round does not include connecting to a vehicle or charger, contactor control, high voltage, real charging payments or mass-production acceptance.

## Project progress

[HotWire PR #1](https://github.com/sickcell6000/HotWire/pull/1) keeps the low-voltage engineering progress. [This documentation change](https://github.com/sickcell6000/HotWire/commit/6249d6a6654f0bbd666e6441c5b6e37545fcc90b) only touches `docs/pilot-b1-progress.md`. At submission time the PR was not merged, the main branch was unchanged, and no local designs, code, data packages or production files were attached.

## Rerunning and modifying

- To see the process, open [Pilot-Parity.html](reports/parity/Pilot-Parity.html) and [Pilot-Sampling.html](output/Pilot-Sampling.html). The pages embed their data and need no network.
- On Windows, extract the Windows x64 engineering package and run the commands below in PowerShell in that folder. This is an unsigned local tool. Existing directories are not overwritten.

```powershell
.\parity-check.exe --full ".\Current results 01"
.\sampling-check.exe ".\Timing report 01"
Get-FileHash ".\Current results 01\SHA256SUMS", ".\Timing report 01\SHA256SUMS" -Algorithm SHA256
```

- When modifying from the Rust workspace, start with the [session main logic](model/src/bench/session/compat.rs), [responses and simulated readings](model/src/bench/session/compat/demo.rs) and the [tests](model/src/bench/session/compat/regressions.rs). The archive keeps three offline crates and excludes device firmware. The first build needs to fetch pinned dependency versions; after that it runs offline.

```sh
cargo test --locked --offline --release -p pilot-b1-model -p pilot-b1-sense -p pilot-b1-bench -- --include-ignored --skip sampled_grid --skip qualified_grid --skip delivery_edges --skip delivery_full
cargo run --locked --offline --release -p pilot-b1-model --bin parity-check -- --full report-01
cargo run --locked --offline --release -p pilot-b1-model --bin sampling-check -- sampling-01
```

`sampling-check` reruns the two short timing suites using the fixed sampling times. The four longer regressions can be run separately as described in the source package README. Without `--full`, `parity-check` still recomputes the baseline, the non-zero reading variations and the static update model, and the timing page reads the already verified tables. Neither program reruns ngspice, KiCad, the upstream comparison, the C decoder or the virtual machines; those are results checked separately on the development side. [Checksums](output/Pilot-Parity.sha256) for the Windows engineering package, portable source, power supplement package, quotation data, five-page form and two evidence lists can be checked from this directory. SHA-256 only confirms content consistency.

You can also open the [interactive power chart](output/Pilot-Power.html) to see the per-stage voltages and contact assumptions. To verify the power calculations yourself, extract the power supplement package and follow the [Rust rerun notes](verify/power/README.md). The vendor model is not distributed with the package.

[Full verification record](reports/parity/verification/README.md) · [Power and temperature](reports/parity/verification/POWER.md) · [Harness and manufacturing review](reports/parity/verification/BOARD.md) · [Historical comparison](NORMAL.md)
