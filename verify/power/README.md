# Rust supplementary tools for low-voltage power calculations

[Results and scope](../../reports/parity/verification/REGULATOR.md) · [Contact geometry and current sharing](../../reports/parity/verification/CONTACTS.md)

For analyzing existing offline data and fixed equivalent circuits only. These tools have no network access, board drivers, charging equipment or power control. The checking environment is Linux x86-64, Rust 1.100.1, ngspice 42 (KLU) and sha256sum. Use a new output directory; inputs are read via relative paths in this directory and the project. This is separate from the Windows rerun of the two-end communication.

## Recomputing the existing geometry and completed cases

Run from the top level of `pilot-b1` or the supplement package. The commands below assume a Rust toolchain that can compile and run natively. Offline compilation needs no network. The endpoint test needs the bench, sense and reports data at the same level.

```sh
out=$(mktemp -d)
rustc --edition=2021 -O verify/power/sharing.rs -o "$out/sharing"
"$out/sharing" "$out/review"
cmp "$out/review/host.csv" reports/parity/verification/contacts/host.csv
cmp "$out/review/peripheral.csv" reports/parity/verification/contacts/peripheral.csv
sh verify/power/run-endpoints.sh
rustc --edition=2021 -O verify/power/budget.rs -o "$out/budget"
"$out/budget" "$out/cross.csv"
cmp "$out/cross.csv" reports/parity/verification/regulator/cross.csv
```

- [sharing.rs](sharing.rs) embeds the [power supply matrix](terminals.csv) and computes the current in the six positive contacts and two peripheral contacts using a fixed 20 °C copper resistance.
- [run-endpoints.sh](run-endpoints.sh) copies the files needed by the older offline calculation program into a newly created temporary directory, adds one test from [endpoints.rs](endpoints.rs), and uses the existing steady-state solver and the [ground return matrix](returns.csv). The output location is shown on the last line. It can be compared with the [endpoint table](../../reports/parity/verification/contacts/endpoints.csv). The test uses a reduced resistance matrix; the CAD is not re-meshed.
- [budget.rs](budget.rs) reads the archived endpoint table, 72 capacitor steps and 18 formal switching summaries, checks each key and baseline, and merges them into 432 rows. After updating inputs, save the results separately, check the differences and recompile; old judgments must not be reused.

## The regulator's original vendor model

Obtain [SNVMC56](https://www.ti.com/lit/zip/SNVMC56) yourself under the terms on the [TI product page](https://www.ti.com/product/TPSM53604#design-tools-simulation), and put the path of the unmodified `TPSM53604_TRANS.LIB` in the environment variable `TI_LIB`. This package does not include that model. The SHA-256 of the ZIP is `631b5379eba6c3a393d91916dd41633be5f8ae02907d6958d647cc31778da40d`. The SHA-256 of both the original file and the compatibility version is checked by [study.rs](study.rs). A different version or different line endings stop the run; other inputs are never accepted arbitrarily. The conversion handles nested parentheses in parameters, continuation lines, line breaks and whitespace between decimal points. It has not been proven that the behavior is identical before and after conversion for every vendor-specific syntax.

```sh
out=$(mktemp -d)
rustc --edition=2021 -O verify/power/study.rs -o "$out/generate"
rustc --edition=2021 -O verify/power/buck-trace.rs -o "$out/reduce"
"$out/generate" "$TI_LIB" "$out/runs"
"$out/reduce" --header
(
    cd "$out/runs/a3" || exit 1
    ngspice -b -r trace.raw -o solve.log trial.cir &&
    "$out/reduce" 180 160 160 0
)
```

This must be run in the case directory so that the `.spiceinit` there is read. Each case is computed independently; always confirm that the log ran to completion. If there is a stop, a non-converging solve, a warning or extra data columns, check the differences first. The above is the a3 example that has already been rerun. The generator only creates the 33 cases in a new directory; the reading arguments for each are listed below.

| Case | First step, hold and post-return times (µs) and mode | Analysis target |
| --- | --- | --- |
| c01–c18, c09 replaced by a3 | `180 160 160 0` | 18 load sets |
| a1–a6 | `180 160 160 0` | 6 solver settings; the duplicated a3 is solved only once |
| vendorN, vendorD | `180 200 180 0` | TI Figure 8-4 scenario |
| coldA–coldH | `5420 160 160 1` | Cold start metrics up to 5,100 µs only |

[buck-trace.rs](buck-trace.rs) reads only the eight-channel, real, little-endian binary results produced by the local ngspice. Crossings are found by linear interpolation, and a time-weighted integral handles non-uniform sampling. [settle.rs](settle.rs) provides `"$out/reduce" --startup-window`, used only in the already solved coldA–coldH directories. The columns follow the [cold start settling table](../../reports/parity/verification/regulator/settles.csv) with the leftmost case name removed. Cold starts C–H use no load or a resistor; nothing after 5,100 µs is interpreted as a step response. Case A does not reach the target by the cutoff time, so its tail data is not used. The raw files contain headers such as dates, so do not expect the raw file hashes to match after recomputation. Compare the values and the recorded versions, and keep all failed cases.

```sh
for f in sharing study buck-trace budget
do
    rustc --edition=2021 --test -D warnings -O "verify/power/$f.rs" -o "$out/test-$f" &&
    "$out/test-$f" || exit 1
done
```

This run independently executed 3 current-sharing tests, 2 generator tests, 5 waveform interpretation tests and 3 margin tests, plus 1 endpoint test in the temporary workspace. These 14 tests are counted separately from the 84 offline tests in the main workspace. Vendor confirmation and physical board acceptance testing are not done yet.
