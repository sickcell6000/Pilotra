# Pilot B1 document evidence review

**2026-12-15, no hardware release conclusion yet.** The [interactive version](../Pilot-B1.html#evidence) describe the current design and the limits of the evidence.

## What is reviewed

This checks whether a report can support a specific claim. There are no real-vehicle tests, operator bills, owner personal data, device inputs, external communication or control outputs. All three kinds of claim currently lack independent empirical evidence and cannot be approved. Passing unit tests only shows that this classifier works according to its intended rules.

| Topic | Four items read in order | Project status |
| --- | --- | --- |
| AUTH billing authorization | Account holder approval, authorization scope, billing attribution, audit trail | Not verified |
| PHYSICAL measurement consistency | Independent source, record validity, state match, direction authorized | Not verified |
| STOP stop confirmation | Event record, stop report, independent evidence of the end state, final records consistent | Not verified |

## Synthetic data

Each topic has 81 permutations. The three topics total 243 records and use the same three-valued classification. These permutations deliberately cover every option and cannot be used to estimate device error rates. See [items.txt](items.txt) for the detailed field names. [examples.csv](examples.csv) identifies records by topic and `example` number, from 00 to 80. The web page numbers them 01 to 81 in reading order, and shows the corresponding ID on the right when one is selected.

| Raw value | Meaning |
| --- | --- |
| supported | A record supports this claim |
| missing | The corresponding record is missing |
| contradicted | A record contradicts the claim |

If any record contradicts, the classification is conflict. Otherwise, if even one item is missing, it is insufficient. Only when all four items are supported is it marked consistent. Consistent records still cannot prove that the source is genuine, that it is electrically safe or that the operation is permitted.

## Reproducibility

The [standalone Rust source](src/main.rs) needs only the standard library. This sub-project uses its own Cargo workspace and lock file and does not depend on the device project. The commands below apply only to this document review directory.

```text
cargo test --locked --offline
cargo run --locked --offline --quiet
```

The output is a CSV of the built-in data. The [eight tests](checks.txt) cover completeness, conflict precedence, missing approval and missing independent evidence. The debug and optimized builds on Linux and the optimized build on Windows produce byte-for-byte identical output. Output files use UTF-8 and LF. The SHA-256 of `examples.csv` is `2752b898fe333382a50812be24bf45d8c898d1e6e857e4fa109b56637e4c91a7`.

## Scope and sources

For research background, see the [USENIX WOOT ’26 paper](https://www.usenix.org/conference/woot26/presentation/chen) and its [Section 7 discussion of defenses](https://www.usenix.org/system/files/woot26-chen.pdf#page=10). The four-column rules and synthetic data used here are this project's own document examples. The paper's experimental results come from the authors' research samples and are not applied to this project.
