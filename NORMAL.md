# Pilot B1 offline Rust verification of normal DC charging

**2026-12-15 Under engineering review, prototype fabrication on hold.** Under both protocols, the Rust EV/charger pairing goes from standby through charging, stopping charging and disconnecting. It can be rerun locally; there are no acceptance test records yet for a physical board, charging connector, vehicle or energy transfer.

[Open the EV/charger communication log](reports/normal/Pilot-Normal.html) · [Per-item prototype review table](reports/normal/verification/review.csv)

## How to follow one complete charging session

1. Open the interaction log; by default it shows the long 40% to 80% test. Switch between DIN 70121 and ISO 15118-2, and pick any stage under "Communication sequence" to see each end's message count and state at that point.
2. Under "Energy and SOC", enter a round number or drag the slider. The raw meter result of every round is kept in the file. Switch to "Current" to compare demand, report and the charger limit. Curves are drawn from sampled points, and the two points on either side of each change are always kept.
3. Switch to "Charger derating": the limit drops in round 3, and the EV side adjusts its next request after receiving the response. Choose "Demo battery" to see the difference between the accelerated SOC and the energy accumulated by the meter.
4. "pyPLC comparison" explains the upstream EV-side decision order. "Prototype check" lists the items the board fab, module vendor and engineering still need to confirm.

### What can actually be rerun

Extract the Windows x64 package to a writable location and run `normal-check.exe` directly. By default it creates `pilot-normal-<timestamp>` in the working directory; open the `Pilot-Normal.html` inside it. There is no installation step, and it needs no Python, web server, network or hardware. This is an unsigned local engineering tool. In PowerShell you can specify an output directory that does not exist yet.

```powershell
.\normal-check.exe .\run-001
```

It accepts only one new directory name, and the parent directory must already exist. Exit code 0 means this run's model assertions and file writes succeeded. `SHA256SUMS` is written last on completion. Use a new directory for each rerun to avoid mixing results.

## Three layers of evidence

| Check | What was actually compared this time | Conclusion it can support |
| --- | --- | --- |
| Upstream Python decisions vs. Rust port | 11 scenarios, 930 processed round trips, plus 171 numeric time points, connection levels and timeout limits | The extracted conditional branches, polling, timing and values match. The full Python program was not started |
| Rust pairing of both ends | 27 scenarios per protocol, 5 processing times, 270 runs in total | In a fixed, closed virtual environment, every scenario reaches its expected outcome, including normal rejection or protective termination |
| Independent format and arithmetic checks | Additionally re-encoded 588,474 delivered EXI documents with EVerest libcbv2g. The 61,036 meter records at standard timing were also integrated in decimal | Every document is read completely and is byte-for-byte identical, and every meter value matches. This cannot prove the physical channel or third-party interoperability |

The reference is [uhi22/pyPLC @ b94eac9](https://github.com/uhi22/pyPLC/tree/b94eac949cf80cbb359a5b02eb33b30b16479c9e). No user-modified Python version was obtained. The application simulator is Rust throughout, including the state machines of both ends, the virtual environment, test judgments and export. The HTML is drawn with local JavaScript. Python, the C reference implementation, ngspice, KiCad and browser checks are each used only for additional verification.

### Where features live and how they differ

| Normal charging feature | Rust implementation | Coverage and limits |
| --- | --- | --- |
| Standby, pilot state, connection lifetime | [Connection management](model/src/bench/connection.rs), [low-voltage conditions](model/src/bench/fixtures.rs) | Timing of each layer and repeated entry and exit. PP is only a presence condition. CP uses existing SPICE checkpoints |
| Pairing, discovery, channel setup | [Closed pairing](model/src/bench/link.rs), [in-memory network](model/src/bench/network.rs) | Synthetic single-pair SLAC state exchange, SDP, IPv6, UDP, TCP. No network interface or real modem |
| Protocol negotiation | [Fixed-list selection](model/src/bench/negotiation.rs), [two-end session](model/src/bench/session.rs) | A complete session offers one protocol at a time. Another 12 protocol selection checks cover the order of both lists and 2 cases with no common protocol |
| Session setup, service discovery, external payment selection and authorization | [Codec](model/src/bench/messages.rs), [value check](model/src/bench/ledger.rs) | Checks the selected service, simulated external authorization (EIM), waiting, rejection and timeout. No billing or real payment |
| Parameters, locking, cable check, precharge and start of power delivery | [Virtual circuit and battery](model/src/bench/hardware.rs), [wait decisions](model/src/bench/policy.rs) | Stays or ends if readiness is not reached; simulated readback does not prove the actual contact or insulation state |
| Current demand, reporting, current limiting, step-down derating and charge target | [Per-round check](model/src/bench/ledger.rs), [timing](model/src/bench/cadence.rs) | Checks units, SOC, limits and accumulated energy. The fixed battery model has no chemistry or thermal model |
| Stop, welding check, session end and release | [EV session and shutdown](model/src/bench/session.rs), [charger worker thread](model/src/bench/worker.rs), [completion conditions](model/src/bench/audit.rs) | EV stop, target reached and protective shutdown are separate. Handling of a charger-initiated stop has a known difference |
| pyPLC work cycle and decisions | [Rust upstream behavior model](model/src/bench/upstream.rs), [numeric baselines](model/tests/vectors/) | One time step is 30 ms. Only abstract actions and values are passed, which preserves upstream waiting, readback and shutdown habits |

The codec pairing uses a [pinned version of Rust Donar](https://github.com/SiebrenW/Donar/tree/701f464e65bb2b5419ed9ab81e779fc140a309b8), smoltcp 0.14.0 and iso15118 0.10.0. The EVCC main thread and a private SECC worker thread each maintain their own application state and send V2GTP and EXI over the in-memory network. Both ends share a virtual clock and physical quantity model. This round uses DIN 70121 as the pyPLC EV-side baseline; the general ISO 15118-2 DC flow is an extension. AC, ISO 15118-20, TLS, certificate-based Plug & Charge, bidirectional power, back-office operations and any operation of external equipment are not verified.


### Reading the upstream comparison

- In the [EV-side state machine](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L361-L615), authorization, parameters and cable check still complete on the last allowed poll (120, 60 and 61 respectively); waiting longer takes another shutdown path. In the [work cycle](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/pyPlcWorker.py#L79-L92), the hardware simulation runs before the application layer. The comparison model keeps two behaviors: the first current response still reads the previous cycle's 0 A, and the virtual pilot state changes only one cycle after entering protective shutdown.
- The [charger-side stop](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmEvse.py#L392-L401) is a confirmed difference. The [EV-side decision](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L118-L124) and [stop decision](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L682-L705) make the upstream behavior model enter protective shutdown in this scenario without receiving a SessionStop response. The Rust codec pairing continues to complete power delivery stop, welding check and SessionStop. Both paths are kept as regression cases. The former is not counted as a normal end.
- The [per-stage comparison](reports/normal/stage-comparison.csv) takes 10 scenarios that can be mapped, compared once each for DIN and ISO. Consecutive requests of the same kind are merged first, then the order is checked. 18 pairs have the same order and 2 are the difference above. The 11th upstream scenario only checks the last allowed retry. This comparison does not mean every field, poll count or timing is identical to upstream.
- The [upstream demo battery](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/hardwareInterface.py#L622-L631) starts at 20% and adds 0.5 percentage points every 30 ms while the simulated command is active. It requests a stop once it sees at least 98%. The comparison model decides at 98.5%, and the codec pairing at standard processing time decides at 99%. The latter takes 46 responses and 8.014 s, and the meter accumulates only 3.049 Wh. Neither treats the accelerated percentage as real energy.
- Timing uses fixed assumptions. The upstream behavior model takes one virtual cycle each way, with measurement noise set to zero. The [upstream charger code](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmEvse.py#L235-L242) reads the wait time before the stop-charging response, but the [settings template](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/doc/pyPlc.ini.template) does not specify that value. Here 1 second is assumed and rounded up to 34 cycles; it is not treated as the default for every device.
- Upstream enters CP C first and then waits for locking; the codec model first waits for virtual lock confirmation. The upstream demo setting requests 270 V, while the paired demo model limits it to 230 V. The two have different precharge readiness conditions. With a combined 14 ms per round at both ends, this test found that the paired model could treat precharge as ready too early; it now has both ends check the last stable state together, with a regression test added. This is a virtual model fix and cannot directly set a threshold for physical equipment.

### Source of the per-round comparison data

The [upstream decision data](model/tests/vectors/decisions-b94eac9.json) keeps the 11 computed output sets. Verification takes only the state transitions, counters, waits and stop decisions on the normal path in lines 230 to 811 of the pinned EV-side version. Message exchange and device actions are replaced with fixed readiness, clock, value and state flags, and controlled charger reports are supplied per scenario. The battery, voltage and cable clocks run first, then the application decisions. Only requests and responses already processed by the EV side are counted. No physical messages, identifiers, raw packets or device inputs are included.

Each row contains, in order: stage, request time, charger response time, EV processing time, processing decision, published half-percentage points, reported tenths of a volt and tenths of an ampere. Times are in ms; an empty value means the step has no such field. Rust compares every record, the order of state actions, the final charge and the total time. The [raw computed samples](model/tests/vectors/pyplc-b94eac9.csv) also come from the demo, authorization and battery arithmetic in [hardwareInterface](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/hardwareInterface.py#L454-L500) and the pure timing segment of [cableChecker](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/cableChecker.py#L65-L74). The [connection and timeout values](model/tests/vectors/worker-b94eac9.json) come from [connMgr](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/connMgr.py#L63-L141) and the [timing decisions](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L186-L203).

## Offline results

Of the [54 standard-timing summaries](reports/normal/sessions.csv), 28 end normally and 26 are blocked or aborted as expected. Each protocol has 14 normal and 13 controlled ends. At the end of every run, the model output is off and back at CP A. The output flag cannot prove the physical contact state. The [270 runs](reports/normal/schedules.csv) grouped by timing include the 54 standard-timing sets and contain 283,066 current responses in total.

| Processing time at both ends, long test | Current responses per protocol | Virtual duration | Accumulated energy |
| --- | ---: | ---: | ---: |
| 2 ms | 31,375 | 53 min 21.54 s | 16,000.133 Wh |
| 6 ms | 30,191 | 53 min 21.60 s | 16,000.079 Wh |
| 14 ms | 28,073 | 53 min 21.81 s | 16,000.391 Wh |
| 36 ms | 23,532 | 53 min 22.19 s | 16,000.349 Wh |
| Variable | 26,818 | 53 min 21.84 s | 16,000.110 Wh |

On a 40 kWh virtual battery, going from 40% to 80% adds 16 kWh. The long test at standard processing time has 60,414 application messages per protocol and 3,201,602 ms of virtual time. The first response that reaches the target triggers the stop, so it ends 0.079 Wh above the target. The processing time in the table covers only the virtual computation at both ends; the current loop has an additional 100 ms polling time. These times do not measure the real latency of the PLC, operating system or cabling.

### Energy and protocol cross-checks

- The virtual battery integrates on every time step. Rust also splits intervals by the values decoded at the receiver and the times at which the charger makes decisions, and checks them with an independent integer accumulator. The [61,036 standard-timing meter records](reports/normal/meter.csv) are recalculated again in decimal by watts and seconds, rounding only when outputting mWh. 60,944 records check SOC against energy and 92 against the demo clock. The [grouped results](reports/normal/verification/verified-meter.csv) keep the no-response cases without fabricating readings.
- The initial energy of the default battery is reconstructed as capacity times target percentage minus the requested energy. Cases close to the target may start at 79.9% or 79.975%; the communication fields only carry integer percentages. In cases where the current response times out, no reading is received, but the model meter still accumulates 371 mWh at standard timing.
- Another Rust decoder checks 63,389 protocol negotiation or ISO 15118-2 documents at standard timing. The test-only [EVerest libcbv2g](https://github.com/EVerest/libcbv2g/tree/e837e14d24683f47dca77ac292cdb98d9436de36) on Linux x86-64 also compares all 588,474 EXI documents across the 5 processing times, covering negotiation, DIN and ISO. Delivered repeated polls are counted separately; undelivered responses, SLAC, SDP and TCP headers are not counted. The [independent counts per set](reports/normal/verification/exi-compare.csv) match the Rust export.
- The [486 equipment and segment conditions](reports/normal/equipment.csv) cover both protocols with three values each of battery voltage, EV-side limit, charger-side limit, initial SOC and memory read length. Cold start summaries were also checked for [52 re-created pairings](reports/normal/new-pairs.csv). Re-creating the simulator is not the same as repeatedly unplugging or rebooting the same physical board.


## What is still missing before prototyping

**Recommendation: do a circuit and manufacturability review first and hold off on releasing prototype files.** The most valuable work right now is getting written conditions from the PLC module vendor, the stackup and tolerances from the board fab, and harness mating data. Any of these three can change the layout. The following are this version's engineering recommendations; formal release criteria are approved by the responsible engineer.

| Priority item | Current evidence | Recommended before releasing the low-voltage engineering sample |
| --- | --- | --- |
| On-board PLC | Both boards have candidate modules for different roles; the software only simulates the protocol. The synchronization notes in the vendor documents still need to be applied to the actual version | Confirm the PEV and EVSE roles, part numbers, firmware, lead time and the SECC DC use case. Ask the vendor to confirm in writing the synchronization conditions and whether an external reference is needed. [Module datasheet §12.2](https://chargebyte.com/assets/downloads/datasheet_plcstampmini2_rev13-2.pdf) |
| USB-C power and temperature rise | The design assumption per board is USB-C PD 9 V / 3 A. Three operating points per board are within budget; two stress conditions, heavy load and high line loss, exceed it. An ordinary 5 V supply does not meet this version's assumption | Restrict the supported supplies, cables and maximum load. Confirm start-up inrush, load transients, brown-out recovery and the thermal budget. The existing [DC calculation](reports/circuits/power.csv) and [start-up capacitance estimate](reports/circuits/ramp-screen.csv) do not include full power negotiation or a dynamic model |
| CP, PP and swappable harnesses | Of 24 CP low-voltage models, 12 meet all conditions, and 7 capacitive stress conditions and 5 fault conditions are blocked. With a fixed reference for the negative measurement, only 11 mV of margin remains to the project's lower bound. Assuming ±5 mV reference measurement error, the margin is 340 mV | Define the valid harness load, actual mating part numbers, harness identification, lock readback and calibration. Confirm the vehicle inlet and connector side separately for CCS1/CCS2. Check the [pilot conditions](reports/circuits/cp-sweep.csv) and [calibration estimate](reports/circuits/cp-calibration.csv) |
| PCB and assembly | KiCad 9.0.9 reran ERC, DRC and schematic-layout consistency on both boards: 0 violations, 0 unconnected. USB differential nominal value 90.0994 Ω, tolerance sweep 79.2122 to 101.7668 Ω. 4 of 16 corners exceed the project's 90 Ω ±10% condition | Get written confirmation from the board fab on stackup, impedance and process capability, and from the assembler on footprints, pads, stencil, BOM and mating clearance. The nominal STEP models still have [2 EVCC](reports/EVCC/step-check.json) and [5 SECC](reports/SECC/step-check.json) through-hole terminals awaiting a physical fit check. [USB calculation](reports/usb-screen.csv) |
| Software and acceptance | The Rust version runs the tested offline sessions end to end. Upstream and the codec pairing differ in charger-side stop, precharge conditions and lock order. No full-system image acceptance | Settle the expected stop and abnormal shutdown behavior, plan a low-voltage test bench, version tracking, failure criteria, power-loss recovery and rollback to the previous version, and complete an independent circuit and safety review |

### How to read the model run counts

After rerunning ngspice and the circuit calculations, the 16 [CSV files are byte-for-byte identical to the project data](reports/normal/verification/circuit-equality.csv). The [harness/pilot cross test](reports/normal/harness.csv) is 24 CP models × 30 PP test points × 2 protocols. 720 sets did not start pairing because presence was not detected, 360 were blocked by the pilot conditions, and 360 completed a fixed short session. PP represents only presence detection; harness ratings, pinout and mechanics are not verified.

The [power condition cross-check](reports/normal/power-screen.csv) combines 5 sources and 5 loads per board against the budget, 625 combinations in total. Classified in order, 525 do not meet the source assumptions, 64 exceed the power budget and 36 meet both. These are deliberately chosen calculation conditions and do not represent product yield, real failure rates or 625 USB PD negotiations. The 393,216 values in the calibration table are 4 states × 3 reference assumptions × 32,768 corners; there are not that many physical boards.

### Acceptance after sample boards

- Only the low-voltage engineering sample can confirm independent boot of each board, self-test, power negotiation, measured power, temperature rise, firmware update and rollback. ARM64 emulation only checks the application's execution results; it does not emulate the boot, storage, peripherals or physical PLC of a complete CM4.
- Both boards should first be verified on an isolated low-voltage test bench. Pilot waveforms, calibration error, real harnesses and interoperability with the on-board PLC must be measured. The two reserved SECC signals stay unloaded. The full model and purpose of the old dual relay have not been approved, and contacts marked DC 30 V must not be used for high-voltage DC on that basis. [OMRON relay usage limits](https://www.ia.omron.com/product/cautions/36/safety_precautions.html)
- Before any use with real vehicles, charging equipment, high voltage or mass production, a qualified engineering team must independently verify protection, isolation, EMC, interoperability and the applicable standards. Digital communication and equipment safety need separate acceptance. [IEC 61851-23](https://webstore.iec.ch/en/publication/32973) and [IEC 61851-24](https://webstore.iec.ch/en/publication/32582)

## Code and how to rerun

Run from the `pilot-b1` working directory that contains `Cargo.lock`. The commands below use cached Rust dependencies at pinned versions; if the cache is missing, fetch the specified dependencies first in a development environment with network access. The program itself needs no network at run time.

```sh
cargo fmt -p pilot-b1-model --check
cargo clippy --locked --offline -p pilot-b1-model -p pilot-b1-sense -p pilot-b1-bench --all-targets -- -D warnings
cargo test --locked --offline --release -p pilot-b1-model -p pilot-b1-sense -p pilot-b1-bench -- --include-ignored
cargo run --locked --offline --release -p pilot-b1-model --bin normal-check -- run-001
```

The [entry point](model/src/bin/normal-check.rs) produces 10 CSV files, JSON, a single-file HTML and a SHA-256 list. To adjust the state logic, start from the [upstream behavior model](model/src/bench/upstream.rs), [normal session](model/src/bench/session.rs) and [regression cases](model/src/bench/normal_tests.rs). After changes, rerun into a new directory. If unexpected differences appear, check the behavior item by item; do not simply overwrite the fixed reference values with the new results. This workflow currently only updates the local simulator.

The [post-export Rust recheck](model/src/bin/normal_check/readback.rs) first reads the files back from the new directory and checks CSV fields, JSON, the data embedded in the interactive page, every result set and the file hashes, and only then writes the completion list. It also recalculates the meter from the times and magnitudes of power steps. For a model with zero initial power, the accumulated energy at time t equals the current power times t, minus the sum of each power change multiplied by the time it occurred. This uses the midpoint of 3 ms at both ends in the standard case and is interpreted separately from the segmented integration done at run time using charger decision times. Two additional regression tests cover state descriptions containing commas and energy for ramping up, ramping down and going to zero.

The [checksums for this version](output/Pilot-Normal.sha256) cover the Windows archive, summary PDF, this document and the two lists. Running `sha256sum -c output/Pilot-Normal.sha256` from the `pilot-b1` directory verifies these five files. The list records content consistency; it is not a signature or a hardware safety certification.

| Target | Tests passed this time | Evidence |
| --- | ---: | --- |
| Linux x86-64, WSL | 65 | [51 model, 10 interpretation, 2 export, 2 calculation tests](reports/normal/verification/linux-x64.txt) |
| Linux ARM64, QEMU user mode | 65 | [Shared test results](reports/normal/verification/linux-arm64-qemu.txt) |
| Windows x86-64, native | 63 | [Shared model, interpretation and export tests](reports/normal/verification/windows-x64.txt), excluding the two additional Linux calculation tests |

Rust 1.100.1. The Linux targets are musl executables for x86_64 and aarch64; Windows is x86_64-pc-windows-gnu. All 13 files produced by the three runs are [byte-for-byte identical](reports/normal/verification/platform-equality.csv). The three rows share tests and are not summed as independent scenarios. The normal tests include the long tests that are usually skipped. [A separate isolated run](reports/normal/verification/offline.txt) in a Linux network namespace with only the loopback interface still produced exactly the same 13 files. The Windows tool does not include the extra checks below.

- **External reference** On x86-64 Linux, using a prepared clean libcbv2g source tree, a C compiler, ar, git, the Rust musl target and a dependency cache. Enter `model` from the working directory and run the commands below. The last argument must point to the locally pinned source. The tool first checks the version, data structure sizes and alignment, then runs the tests. [Verification program](model/tools/check-reference.rs) and [this run's output](reports/normal/verification/reference.txt)
- **Circuit calculations** Separately, in a Linux environment with ngspice 42, run `cargo run --locked --offline --release -p pilot-b1-bench -- circuits-new` from the working directory to output into a separate directory. The communication model reads the project checkpoints from compile time; a new circuit model must be independently reviewed first.
- **Schematic and layout checks** Both boards were verified on a copy, and the hashes of the six source files were checked. [EVCC ERC](reports/normal/verification/EVCC-erc.txt), [EVCC DRC](reports/normal/verification/EVCC-drc.txt), [SECC ERC](reports/normal/verification/SECC-erc.txt), [SECC DRC](reports/normal/verification/SECC-drc.txt). Passing the rules cannot prove that parts, power or mechanics actually work.

```sh
cd model
rustc --edition=2021 --target x86_64-unknown-linux-musl -C linker=rust-lld tools/check-reference.rs -o check-reference
./check-reference /path/to/pinned/libcbv2g
```

"Baseline" in the reports means the external checks completed separately on 2026-12-15. The local tool checks the hashes of the run summaries; it does not automatically rerun the C reference implementation, the circuit calculations or the CAD checks. After updating any related code, they still need to be re-verified separately.
