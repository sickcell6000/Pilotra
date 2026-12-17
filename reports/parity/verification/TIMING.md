# When the observer program actually receives B or C

[Back to the five reviews](../../../PARITY.md) · [Interactive sampling chart](../../../output/Pilot-Sampling.html) · [Per-round communication](../Pilot-Parity.html) · [Verification overview](README.md)

**HOLD: hold off on prototype fabrication.** There is a time gap between the EV side entering C and the program seeing C. In the tick the stop reply arrives, the model immediately records a simulated disconnect. Only after that does it wait for the B report before further diagnostics. The fact that both sides can complete after waiting does not imply that the actual voltage has dropped or that the mechanical lock can be released.

This report distinguishes three kinds of time. The application step is 30 ms. Each sensor window is about 50 ms. How long the computer actually takes to finish the tests is used only to reproduce the environment. Both endpoint demos run inside the model; no interface to connected charging equipment is opened.

## 1. Sensor windows and the first valid report

rp2040js 1.4.3 is driven with the same [B1 observer image identification data](observer-inputs.sha256), the [analog waveforms of both boards](../../circuits/wave-nominal.csv) and the [low-voltage PP calculations](sense/pp-inlets.csv). Only switching between steady-state B and C is tested; plug/unplug transients, contact bounce or a real lock are not simulated. CCS1 uses the original fixture's 150 Ω with the latch not pressed. CCS2 uses 1,500 Ω. SECC does not classify the EV-side resistance. This does not resolve the [harness issue](BOARD.md) where the additional coding resistor may invalidate 9/15 nominal conditions.

The [observation script](../../../verify/pico/observe-steps.cjs), for both sides and two harnesses, switches the synthetic signal from B to C at every 1 ms from 180 to 229 ms. Each set takes 10 consecutive reports from the reset state. Every instruction and pin change is checked against four observation-only output points. Rust interprets them through the original [Decoder and Monitor](../../../sense/src/observation.rs).

| Scenario and data used | Earliest to latest valid report | In 30 ms ticks | Observation |
| --- | ---: | --- | --- |
| [Lock signal held stable, B to C](observer/phase-delay.csv) | 49.243184-98.283568 ms | 2, 3, 4 | At the earliest after the next window that can recognize C completes |
| [Same short test, back to B after 150 ms](observer/phase-delay.csv) | 0.323760-49.364176 ms | 1, 2 | When the synthetic signal changes at the end of a window, B may be seen quickly |
| [Lock signal changes only 30 ms after entering C](observer/lock-delay.csv) | 180.323792-229.364208 ms | 7, 8 | After an in-window change, three more consecutive stable reports are needed |

- **Fixed lock**: of [2,000 reports](observer/window.csv), 400 are still in start interpretation and 1,600 are valid observations. In 196, the input is already C when the report completes, but the in-window observation is still B. The [check program](../../../verify/pico/check-steps.rs) and [reproduction log](observer/phase-proof.txt) allow checking every timestamp and the last callback.
- **Late lock**: of [another 2,000 reports](observer/lock-window.csv), 800 are start, 356 have no lock yet, 200 have an in-window input change and 644 are valid. The in-window changes here are a known stimulus; these 200 cannot be used to estimate a failure rate. The [check program](../../../verify/pico/check-locks.rs) and [review results](observer/lock-proof.txt) also confirm that the fixed-lock set is still byte-identical after rerunning with the revised script.
- **Time origin**: the millisecond tag in a report points to the start of the sampling window. In the short test, the simulated callback for the last byte is 50.082032 to 50.444816 ms later than that tag. Using the tag to mean the host has received the data would interpret too early.
- **Control comparison**: the [eight normally completing baselines](observer/phase-checks.csv) share 50 positions per set. When the first cable check request is made 30 ms after C, 0/50 have seen C. At the charger-side reply at 60 ms it is 11/50. When the welding detection request is made in the tick of returning to B it is 0/50, and at the charger-side reply at 30 ms it is 30/50. These are coverage counts at different phases.

## 2. Running the Rust charging communication with each side's own report times

The [pairing logic](../../../model/src/bench/session/compat.rs) and the [sampling delay cases](../../../model/src/bench/session/compat/sampled.rs) use the same EV-charger dialogue. The original `parity-check` keeps the upstream reference times. `sampling-check` rounds the times above up to application ticks, then combines EV-side C, charger-side C, EV-side B and charger-side B separately. Each offset is not treated as a separate piece of hardware. The short-duration late-lock set holds only C; the return to B uses another observation from the fixed-lock set. A full round of continuous observation below verifies this simplification.

| Scope under test | Pairs | Normal wrap-up | Expected protective | Charger waits for C | Premature diagnostics rejected in controls |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Fixed lock, 30 ms per direction](observer/pairs-nominal.csv) | 792 | 288 | 504 | 64 | 144 |
| [Late lock, 30 ms per direction](observer/qualified-nominal.csv) | 256 | 128 | 128 | 0 | 64 |
| [Fixed lock, 144 two-way timings](observer/pairs-by-case.csv) | 114,048 | 42,984 | 71,064 | 768 | 1,728 |
| [Late lock, 144 two-way timings](observer/qualified-by-case.csv) | 36,864 | 19,104 | 17,760 | 0 | 768 |

The 144 already include the first condition of 30 ms per direction. The two sets have 11 and 8 scenarios respectively. The three scenarios where authorization, parameters or lock have already timed out have no new valid lock report, so the late-lock set is not applied to them. The two protocols run separately; ISO 15118-2 uses the same strategy under test as DIN. The normal wrap-up of the short sets takes 60-150 ms and 210-270 ms longer than the upstream baseline of the same case, respectively. Protective wrap-ups keep their original results. A few slow charger-side stop cases are ones where the simulated energy reaches the target first.

Each row of the [fixed-set summary](observer/pairs-grid.csv) and the [late-set summary](observer/qualified-grid.csv) merges 12 reply delays. The two batches process 7,738,776 and 2,531,680 rounds respectively. The controls ask immediately on disconnect, to determine when they would get ahead of the charger-side B report. The last column of the table counts only control results. The corrected wait keeps the original disconnect time, virtual energy and protective decisions.

## 3. Serial transmission and host scheduling sensitivity

The [emulator](observer/emulator.json) still warns that UARTDMACR is unimplemented. The first and last byte callbacks of each report are only 3,944 ns apart, which cannot be taken as real serial line transmission time. Separately, a [Rust calculation](../../../model/tools/observer-transport.rs) replaces this gap with the ideal line time for 30 bytes of 10 bits each at 115,200 bit/s, rounded up to 2,604,167 ns. It then assumes the host spends an extra 0 to 30 ms, swept in 1 ms steps.

The [372-set summary of 18,600 calculations](observer/delivery.csv) covers 600 transitions and 31 host times. With the host spending an extra 0 to 8 ms, the tick ranges stay within those of section 2. From 9 ms, B and late-lock C each have 4 entries outside the original range, and fixed-lock C goes outside from 20 ms. Even when the range is unchanged, a single entry may still move to another tick. 8 ms is an observed value under this set's discrete assumptions and cannot be used as a deadline for a physical system.

The [delay extension test](../../../model/src/bench/session/compat/delivery.rs) uses fixed-lock C at ticks 2-5, late-lock C at ticks 7-9 and B at ticks 1-3, combining the waits of both sides independently. Each timing has 144 plus 81 combinations. Each of the two protocols has eight scenarios with lock reports, with 12 times in each direction. If only the EV side waits for B, it may still be ahead of the charger side's own report, so this extended model also makes the charger side answer diagnostics only after receiving its local B. The simulated disconnect is still in the same tick as handling the stop reply.

Each row of the [full matrix](observer/host-summary.csv) represents one protocol, scenario, lock mode, EV-to-charger time and return time. The [per-scenario summary](observer/host-by-case.csv) combines 4,608 rows into 32. All combinations are checked in two ways: first the [Rust check program](../../../model/tools/observer-summary.rs) compares per-set records with raw times, then every column is derived from all permutations of the report ticks. Each direction's time runs from 30 to 360 ms inclusive, in 30 ms steps.

| Host wait range | Pairs | Normal | Expected protective | Charger waits for C | Charger waits for B |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fixed lock | 331,776 | 171,936 | 159,840 | 6,912 | 1,536 |
| Late lock | 186,624 | 96,714 | 89,910 | 1,728 | 864 |
| Total | 518,400 | 268,650 | 249,750 | 8,640 | 2,400 |

- **Waiting for C.** 6,912 sets wait an extra 30 ms and 1,728 sets an extra 60 ms, all within the model's existing cable check wait period.
- **Waiting for B.** When only the EV side waits, 2,400 control sets request diagnostics before the charger side has received B and are rejected. When the charger side also waits for its own B report, these 2,400 sets each wait an extra 30 ms and recover the same wrap-up type as the original case. The charger side is not made to delay stopping here.
- **Overlapping sets.** 384 sets wait for both C and B. In total 35,601,750 rounds and 71,235,900 model documents are processed. The 18,960 boundary test sets are a subset of these parameters. The [per-item output summary](observer/host-proof.txt) keeps counts, examples and hashes. Overlaps between batches, control sets and reruns of the two test tools are not added up separately. Broad coverage does not guarantee delay, PLC, pairing or safety behavior outside the simulation.

## 4. Bringing full-round sensing time back into the communication flow

The short tests look at the B and C changes separately. To check the effect of long-duration sampling, the same observer program is also run from reset until after the application time ends. Two normal cases each have CCS1 and CCS2 inputs, each run for the EV side and the charger side, for eight uninterrupted time series in total. Each timeline is counted from boot. The communication start offsets relative to each boot are set as below; real delays were not estimated per connector type.

| Scenario | Input | EV-side, charger-side start offset | C report tick, EV/charger | Return-to-B tick, EV/charger | Model end |
| --- | --- | --- | --- | --- | ---: |
| Demo | CCS1 | 0, 15 ms | 7/8 | 1/2 | 14.760 s |
| Demo | CCS2 | 5, 25 ms | 8/7 | 1/2 | 14.790 s |
| DriverStop | CCS1 | 35, 5 ms | 7/8 | 1/2 | 10.920 s |
| DriverStop | CCS2 | 15, 40 ms | 8/7 | 2/1 | 10.980 s |

Ticks in the table are computed from the emulator's last byte callback. Each Demo has 308 reports and each DriverStop 230. In total there are [2,152 continuous records](observer/duration-window.csv), [7,423,446,554 simulated instructions and 33,205,326 ADC sampling calls](observer/duration-passive.csv). The sampling window start tags of the last reports are 12 and 9 ms later than a fixed 50 ms arithmetic sequence. This is accumulated drift of the simulation loop; no physical oscillator error was measured.

**The difference most easily missed is in B.** Predicted from the same nominal phase as the short tests, all eight C keep their original ticks. Of the eight B, two are one tick earlier, two one tick later and four the same. The first row was originally estimated at tick 2 for the EV side and tick 1 for the charger side, while continuous observation received them at 1.758856 ms and 36.784976 ms, i.e. ticks 1 and 2. The [per-item comparison](observer/duration-edges.csv) keeps the predicted and observed times. The two harnesses use different start phases, so the table cannot compare which is faster.

- **Predict first, then verify**: use the original case's event of entering C at 2,940 ms and a synthetic lock signal 30 ms later. From the preselected EV-side C tick, derive when simulated B occurs. After generating each side's full time series, Rust checks that the actual first valid C matches the prediction, and the B time back-calculated by the communication program must also equal the stimulus. If not, the second half of that series cannot be reused. The lock signal stays unchanged after B. Physical lock release is not yet verified.
- **Then check whether both sides accept it**: each runs three arrival times with both protocols: simulated callback, ideal serial time, and ideal serial time plus 8 ms. The cable check and welding detection times on both sides are checked against the latest observation received at that moment, and the latest B at EV-side session end and simulated release is also checked. Both protocols use the same batch of synthetic inputs. All [24 pairs](observer/duration-pairs.csv) agree with the corresponding short-test time combinations, 1,464 rounds in total. All results keep `NOT_VERIFIED`. After adding serial time, the Demo CCS2 charger side sees C at tick 8 instead of 7; the EV-side request time of this set does not change.
- **Review scope**: the [continuous simulation diff](observer/duration.patch) applies only to a temporary copy of the observation script. The [Rust interpreter](observer/check-duration.rs) uses the original sensing library. The [communication review](observer/duration-replay.rs) is added only to a test copy of the project package and reruns the production pairing logic; the production program gains no external data input. The [review results](observer/duration-proof.txt) record the method. This is still a pre-scheduled analog waveform plus after-the-fact timing consistency verification, with no closed-loop physical control, and one fixed waveform is not used to accept different mechanical actions.

## 5. How to rerun and re-check

After extracting the source package, use a new directory as described in the package README. Test with Rust 1.100.1; the first use of the crates requires a prepared dependency cache. When comparing communication content between two reruns, check each generated list in its corresponding output directory. The [original baseline](../SHA256SUMS) and [sensing wait](observer/sampling.sha256) use different directories. The file names of the sensing wait report are also listed in the [cross-platform file table](observer/platforms.csv).

```sh
cargo run --release --locked --offline -p pilot-b1-model --bin parity-check -- --full baseline-01
cargo run --release --locked --offline -p pilot-b1-model --bin sampling-check -- timing-01
```

The four extended matrix tests are run one by one according to the source package's "Advanced regression" section. The [small-table check of the fixed and late sets](observer/timing-proof.txt) and the [full test log](observer/extended-tests.txt) are counted separately. Neither program in the Windows project package is signed; they are only for local recalculation and do not touch devices or write applications onto the board. The sensing timing in both reports is taken from fixed data, so the microcontroller emulator does not need to be installed again. These commands also do not rerun the VM boots.

The [sampling source fingerprints](timing-inputs.sha256) are relative to pilot-b1. To re-check the timing conclusions, check together the image, both boards' waveforms, original actions, measurement interpretation, short-test matrix and continuous series of that time. Any change to hardware revision, harness, serial settings, host software or interpretation window requires reconfirmation.

## 6. Reboot and readback after cut points

The [original ten snapshot boots](guest-boot.csv) used a memory-only system. Another trial uses two independent 64 MiB virtual ext4 disk images. Each role boots six times in a row from its own single disk. Each boot is a new ARM64 VM using QEMU 8.2.2, two virtual Cortex-A72 cores, 768 MiB and Debian Linux 6.12.117+deb13-arm64, with only the local loopback. The two guests each simulate an EV-charger pair in memory; they are not interconnected and do not talk over PLC.

In this batch, A stands for the checked `parity-check` quick mode and B for the newly added `sampling-check`. They are two different offline self-test applications, and these labels apply only to this set. Each interruption happens after the program writes, syncs files and directories and leaves the specified marker, when the host forcibly kills that VM. The first test environment lacked the CRC32C module and stopped before running the program. After adding the module matching the kernel, two new disks were created; only the trials after the rebuild are counted below.

| Order per role | What was actually done | Confirmed result |
| ---: | --- | --- |
| 1 | Write half of the candidate file and interrupt | 799,980 bytes kept; the half file is not taken as B |
| 2 | Read back and run A, store the complete candidate | 8 results and the list verified; pending trial state left |
| 3 | Write the B trial state, then interrupt | No self-test success confirmation yet |
| 4 | Return to A based on the unconfirmed state | A's 9 files verified again |
| 5 | Explicitly start a new trial, run B, interrupt after confirmation | Each guest completes 1,048 sets. 3 results match the list |
| 6 | Cold start, read back B and the previous round's results | Version state, program, results and list match. This round only reads back; B is not run again |

All [12 boots](observer/reboots.csv) match expectations. Offline, [26 files per role](observer/reboot-files.csv) are also compared read-only, checking the two partial files and disk integrity. Both file system checks exit with code 0. The [log summary](observer/reboot-log.txt) and [object fingerprints](observer/reboot-objects.csv) keep the evidence. In the [Rust test fixture](observer/guest-trial.rs), each boot phase is specified by the tester, and assertions confirm what the previous boot left behind. It does not have the functionality of a production boot program.

**There is still no on-board updater.** This trial covers only file consistency at the specified sync points. Power loss during writes, eMMC cache, wear, the CM4-specific boot flow, production signing, version management, health monitoring or automatic recovery are not verified. SHA-256 is used only to compare contents. The test system, disks and kernel are not included in the delivery package.
