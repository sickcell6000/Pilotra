# PLC, Control Pilot and manufacturing checks

[Five reviews](../../../PARITY.md) · [Pre-purchase question sheet](../vendors/vendor-reply.csv)

**The engineering sample board is not yet released.** The design target is two low-voltage control boards, each integrating a CM4, USB-C PD and an on-board PLC. The results below are for manufacturability discussion. There are no manufacturing work orders, finished boards or measured results with charging equipment.

## On-board PLC

The [parts and netlist](board/parts.csv) point to candidate modules for two different roles: the PEV variant I2PLCBMN-ISP-004-T on the EV side and the EVSE variant I2PLCBMN-ISE-004-T on the charger side. The goal is to avoid tearing down consumer modems. The [chargebyte product page](https://chargebyte.com/products/controllers-modules/evse-controllers/plc-stamp-mini-2) and the [module rev.13 datasheet §§12.2, 13, 15](https://chargebyte.com/assets/downloads/datasheet_plcstampmini2_rev13-2.pdf) provide the product scope and ordering codes respectively.

- Both candidates are QCA7005, SPI, version -004, and the documents correspond to firmware 1.2.5. -T with 20 pieces per reel is packaging information; minimum order quantity and sample channels still need confirming. The reflow limit is two cycles, so assembly and rework must be counted together.
- This version has no on-board zero-crossing detection. The datasheet describes coexistence requirements, with the reference usually taken on the charger side. Written vendor confirmation for B1's pure-DC use is still pending. Vendor support for this mode cannot be inferred from the USB-C power levels.
- The [change notice §3.5](https://chargebyte.com/assets/downloads/pcn---plc-stamp-mini-2---introducing-version-004_v1.1-1601374339.pdf) states that the PEV and EVSE coupling component changed from 4,700 pF to 1,000 pF. The load of the whole module involves other components and frequency, so this value cannot be taken directly as the external capacitance below. The [errata](https://chargebyte.com/assets/downloads/errata_plcstampmini2_rev3.pdf) must be checked item by item against the delivered revision and lot. The 3.3 V power budget still needs startup and transmit peak values.
- [M01-M04](../vendors/01-module.md) cover the questions above. The Rust pairing flow can check only software decisions; it cannot measure real coupling, noise, RF loss, coexistence or cross-brand interoperability.

## CP load and sampling

The [fixed circuit](../../../bench/circuits/pair.cir) is run through ngspice 42 by the [Rust calculation program](../../../bench/src/extended.rs). It is split into 2,015 sets with [even split](ext/cp-extended.csv) and 12,090 sets with [six other splits](ext/cp-distribution.csv). Total external load takes 31 discrete points from 0.2 to 47 nF, with the EV-side share at 1, 10, 25, 50, 75, 90 and 99%. Each point uses 64 binary combinations and one nominal condition. Positive and negative supplies, driver equivalent impedance, load, reference voltage, temperature and edge conditions all vary. Some factors are deliberately linked, e.g. complementary references on the two sides; not every possible manufacturing tolerance is enumerated.

| Filter in the [217-set summary](ext/cp-summary.csv) | Passing/14,105 |
| --- | ---: |
| Levels and PWM | 12,516 |
| Recovery time | 9,246 |
| 21-27 µs sampling window | 12,260 |
| All three above | 8,698 |
| Three plus fixed reference, ADC ±4 codes | 8,298 |
| Three plus reference estimate ±5 mV, ADC ±4 codes | 8,614 |
| Same but ADC ±8 codes | 8,589 |
| Same but ADC ±16 codes | 8,535 |

**Why ask about the cable distribution**: with a ±5 mV reference estimate and ADC ±4 codes, the highest sampling point at which all seven splits pass all 65 of their conditions is 4.25 nF. At 8.5 nF, for example, an even split passes 65/65 sets and a fixed reference 57/65. If 75% stays on the EV side, the same total passes only 0/65. These are results of a lumped capacitance model, fixed observation times and project criteria; **4.25 nF is not a cable specification, allowed limit or certification value**. Load figures should not be converted directly into cable length.

The [ADC reading error](sense/cp-error-grid.csv) adds 3,145,728 numeric corners, counted separately from the ngspice waveform runs. Before delivery, the module, both sides and the actual harness still need measurement under use conditions, and re-verification with real calibration data.

## PP and four harnesses

Public Phoenix Contact parts are used here for comparison; no purchase or substitution is specified. The two inlets power their locking mechanisms differently, so only the harness and readback review requirements are kept. This revision is not proven to be able to drive the locking mechanism.

| Example | EV-side vehicle inlet | Charger-side charging connector and cable |
| --- | --- | --- |
| CCS1 | [1211606](https://www.phoenixcontact.com/en-us/products/vehicle-charging-inlet-charx-t1hbi12-dc250-20m1-1211606?type=pdf) lists 2.7 kΩ, 12 V lock | [1105880](https://www.phoenixcontact.com/us/products/1105880/pdf) lists 5 m, 150 Ω not pressed, 480 Ω pressed |
| CCS2 | [1211220](https://www.phoenixcontact.com/en-us/products/vehicle-charging-inlet-charx-t2hbi24-dc250-20m2-1211220?type=pdf) lists 4.7 kΩ, 24 V lock | [1106637](https://www.phoenixcontact.com/en-us/products/dc-charging-cable-ev-t2g4cc-dc40a-50m60esbk11-1106637?type=pdf) lists 5 m, 1,500 Ω |

The [original PP fixture](sense/pp-extended.csv) meets the defined classification under 4,128,768 discrete tolerance conditions. The existing model already includes the local 2.7 kΩ term for CCS1. The extra calculations below only check whether the inlet coding could appear an additional time; they do not claim the delivered combination will necessarily be like this. If the coding and the fixture represent the same load, double counting should be avoided.

The [30 nominal calculations](sense/pp-inlets.csv) cross-check the analytic model and ngspice with the same equivalent circuit. The original assumption matches 15/15. If the inlet coding is also counted, 9 of 15 conditions are judged invalid: the two unplugged states and CCS2 plugged in, each across three supply conditions. "mismatch" in the table means disagreement with the expected label; the two circuit solving methods agree with each other.

| [Tolerance sweep](sense/pp-inlet-grid.csv) with extra coding | Expected label | Judged invalid | Judged another valid label |
| --- | ---: | ---: | ---: |
| CCS1 unplugged | 0 | 884,736 | 0 |
| CCS1 not pressed | 2,644,397 | 9,811 | 0 |
| CCS1 pressed | 1,514,842 | 1,139,366 | 0 |
| CCS2 unplugged | 0 | 884,736 | 0 |
| CCS2 plugged in | 391,976 | 2,262,232 | 0 |
| Total | 4,551,215 | 5,180,881 | 0 |

The [virtual chip and Rust interpretation](observer/pp-recap.csv) also reproduce these 30 conditions. CCS2 1,500 Ω gets the expected label under all three supply conditions with the original assumption, and is judged invalid under all three when the inlet coding is also counted. The other states are deliberately fixed to check PP in isolation; see the [verification log](README.md) for the method.

The 9,732,096 corners are not statistics of real parts. Whether the part resistances appear simultaneously at the board end must be determined by measuring the assembly. First obtain drawings, identification equivalents, load distribution and readback for the four delivered harnesses per [H01-H04](../vendors/02-harness.md), then check the circuit assumptions and interpretation. Existing decision thresholds were not changed, and cable rating was not inferred from the identification state.

## Layout and assembly

- **Schematic/layout consistency**: KiCad 9.0.9 reruns ERC, DRC with all severities, full routing and schematic-to-layout comparison on a copy. [EVCC schematic](board/EVCC-erc.txt) · [EVCC layout](board/EVCC-drc.txt) · [SECC schematic](board/SECC-erc.txt) · [SECC layout](board/SECC-drc.txt). Under the original project rules, neither board has violations, unconnected pads or footprint errors. In total 1,385 netlist nodes, 308 on-board footprints and 310 assembly positions excluding the later-fitted CM4 are compared; the two BOMs total 312 assembled parts. The count differences come from one layout footprint carrying two host connectors, and one later-fitted host per board.
- **Mechanical**: Open CASCADE pre-screens 23,851 component pairs in the two [STEP assemblies](occ/assembly-study.csv) with bounding boxes, then runs 112 and 143 exact distance calculations on the closest ones. The minimum distance between models is 0.80 mm, with no component interpenetration found. Assuming each component is expanded by 0.40 mm, each board has three pairs that need re-checking. [Neighbors](occ/assembly-nearest.csv) · [Sensitivity](occ/assembly-sensitive.csv). Some STEP files are outline envelopes only; harness, mating, servicing, enclosure and real tolerances are not verified.
- **Terminals**: [two on EVCC and five on SECC](occ/assembly-terminals.csv) also have model overlaps with the board material that need checking. Per the [hole size and catalog comparison](board/terminals.csv), the nominal values match the drawings, but it still cannot be inferred that every formed lead will fit. For an ideal 1 mm square cross-section, the diagonal is about 1.414 mm, close to the 1.40 mm nominal hole. Forming, chamfer, plating and tolerance must be considered; hole sizes were not enlarged unilaterally. [Phoenix 1757242](https://www.phoenixcontact.com/en-us/products/pcb-header-mstba-25-2-g-508-1757242) · [1757268](https://www.phoenixcontact.com/us/products/1757268/pdf) · [JST XH](https://www.jst-mfg.com/product/pdf/eng/eXH.pdf)
- **Stencil**: two [Hirose DF40](https://www.hirose.com/en/product/p/CL0684-4033-4-51) per board total 200 paste apertures. Calculated with the existing apertures, the [minimum area ratio](board/stencil.csv) is 0.6481 for a 120 µm stencil and 0.7778 for 100 µm. The [0.66 discussed by TI](https://www.ti.com/lit/an/spraav2a/spraav2a.pdf) serves as a process screening reference. Stencil thickness, actual apertures, solder paste and first-article inspection must be confirmed by the assembler together with the other packages.

## CM4 underside and connectors

[Page 14 of the vendor mechanical data](https://pip-assets.raspberrypi.com/categories/634-raspberry-pi-compute-module-4/documents/RP-008168-DS-4-cm4-datasheet.pdf?disposition=inline#page=14) lists **0 mm usable clearance under the board** for the DF40C-100DS-0.4V at a 1.5 mm stack. Currently neither board has extra components intruding into the 40 × 55 mm CM4 projection. This area should not be reserved for other parts. The original assembly STEP focuses on the envelope above the module; the vendor data was obtained separately to check the underside.

- After coordinate transformation, the [official CM4IO KiCad files](https://pip.raspberrypi.com/categories/1210-design-files) match the centers and sizes of the 200 host pads per board and the centers and diameters of the four 2.70 mm non-plated holes on both boards. Drill, front solder mask and paste data from the existing KiCad output were also compared. Each board has only the expected 204 solder mask openings and 200 paste apertures within the projection. Other component bounding boxes are at least 0.795 mm from the nominal module edge, and other mask and paste opening bounding boxes at least 1.075 mm. [Per-board check](occ/under-host.csv)
- Open CASCADE re-reads the [vendor CM4 model](https://www.raspberrypi.com/products/compute-module-4/): 2,262 solids, 224 of which extend down from the board underside. After removing the two mating connectors, the bounding boxes of 222 solids are used for projection comparison. From the original model and the 1.5 mm nominal spacing, the minimum geometric distance is about 0.447 mm. Assuming a 0.45 mm relative height loss, two locations already need physical re-checking. [Sensitivity](occ/stack-sensitivity.csv) is only for finding locations to inspect. **The vendor's 0 mm usable clearance takes precedence**; this model difference cannot be used to allow new parts.
- EVCC and SECC have 65 and 66 via annular ring bounding boxes, respectively, inside the module projection, and on each board one intersects the projection of an underside solid. No front solder mask opening overlap was found at these locations. Eight silkscreen outline and fiducial line/arc bounding boxes enter the module projection, with no overlap with the projections of the 222 underside solids. Actual solder mask coverage, ink height, standoff height, fastening deformation, foreign matter under the module and the real revision are not verified.
- The [source fingerprints](occ/stack-inputs.csv) are for internal checks. The spacing of the two connector sets, terminals and solder inspection must be confirmed with the actual parts and the vendor's equipment; see [A01-A04](../vendors/04-assembly.md), [C01-C04](../vendors/05-host.md) and the [contact load check](CONTACTS.md). The layout was not modified in this item.

## USB and board-house rules

The [USB geometry of both boards](board/usb-length.csv) is identical. In the original project calculation it is nominally 90.0994 Ω, and 4 of 16 tolerance corners fall outside 81-99 Ω. The [original data](../../usb-screen.csv) is additionally checked with an [independent 2D field solver](../../../bench/tools/impedance.rs), with a mesh aligned to metal boundaries, vacuum and loaded solutions, and energy and flux cross-checks. The 108 rows cover mesh convergence, outer boundary and solder mask assumptions, and do not equal 108 boards. Comparison values are based on a 2 µm mesh and a 2 mm boundary scale.

| [Solder mask assumption](usb/usb-field.csv) | Nominal | Range of 16 sets | Outside 81-99 Ω |
| --- | ---: | ---: | ---: |
| No solder mask | 96.679 Ω | 84.721-109.918 Ω | 6 |
| Conformal on surface | 91.873 Ω | 80.788-104.071 Ω | 4 |
| Gap filled | 88.326 Ω | 77.524-100.324 Ω | 4 |

A CAD solder mask thickness of 15.24 µm and an assumed dielectric constant of 3.8 are used for sensitivity comparison. The results are cross-section estimates; no usable stackup, actual dielectric constant, process tolerance, full-channel eye diagram or board-house TDR measurement has been obtained yet. [P01-P04](../vendors/03-board.md) ask the vendor to list the deliverable stackup and impedance conditions.

**Process review using a Taiwan vendor as an example**: compared against the [Speedy Circuits public rigid board table](https://www.speedy-circuits.com.tw/capabilities_rigid_cht.php) and [KiCad custom rules](https://docs.kicad.org/9.0/en/pcbnew/pcbnew.html). This is the project's own preliminary interpretation; no DFM report from that vendor has been obtained yet.

- The [geometry of both boards](board/public-spec-geometry.csv) has a minimum trace width of 0.162 mm, minimum drill of 0.20 mm and minimum drill center spacing of 0.80 mm. Each has 11 filled-and-capped via requirements. The 0.40 mm electrical test contact pitch is below the vendor's public standard column; advanced testing can be added to the inquiry.
- The [solder mask opening distances](board/mask-spacing.csv) compare 518,593 pairs of same-side pad bounding boxes, then compare inner and outer approximate polygons for 482 close pairs. The minimum gap is about 0.175 mm. Treating irregular pads as plain boxes gives a false 0.05 mm warning; re-checked by shape, that location is about 0.55 mm. This calculation covers only the existing pad openings.
- [Visible text lines and graphics](board/legend.csv) are counted separately. Text is checked with an extra `text_thickness` rule, and graphics are analyzed for sensitivity at the same threshold. At 6 mil, EVCC/SECC have 155/197 text items and 403/528 graphics that are too thin. At 5 mil all text passes, while 388/507 graphics are still too thin. After reopening [four temporary copies with only silkscreen changes](board/silkscreen-trials.csv), neither threshold leaves any text line, spacing or connectivity violations. The production layout was not modified, exported or released. Actual print legibility and process still need confirming.

The [hardware source checksums](hardware-inputs.sha256) cover CAD, assembly lists and mechanical data. Still missing: formal DFM, part availability, host and module revisions, physical inspection and low-voltage functional acceptance testing. [A01-A04](../vendors/04-assembly.md) are the assembly and procurement vendor question sheet items.
