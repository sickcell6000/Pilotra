# Pilotra EV and Station · B2-U A04 review

**HOLD for fabrication.** This branch records engineering progress on the low-voltage communication boards. The design files in [cad](../../cad) remain Pilot B1 at [4444d6c](https://github.com/sickcell6000/Pilotra/tree/4444d6cb56cc6eeb798dbae73b9cfbb43e8488fb). The separate B2 review builds are identified by [PCB digests](boards.csv). This note does not release B2 production files, update the B1 checksum manifests or change Pilotra Core.

Use the **B2-U-A04** rows to identify the latest local boards. Their CAD filenames still start with B2-U. Compare file digests before using measurements. Read the [A04 design and hold points](a04.md), [A03 signal review](a03.md), [terminal data](a03-signal-check.csv) or [A02 notes](a02.md). Run `python docs/b2/check_results.py` to cross-check the public extracts.

## Mounting

[Open the A4 mounting drawing](mounting.svg). Use actual size (100%) and measure the 100 mm scale bar before comparing to an enclosure. Coordinates are in millimetres on the component side with the top left of the board envelope at (0, 0), X right and Y down.

| Item | Nominal dimension |
| --- | --- |
| Board | 164 × 114, four 1.6 mm chamfers |
| H1, H2 | (4, 4), (160, 4) |
| H3, H4 | (4, 110), (160, 110) |
| Hole pattern | 156 × 106, four Ø3.20 non-plated through holes for M3 |
| From each centre to the two adjacent straight edges | 4 |
| From the drill perimeter to each straight edge | 2.40 |

All 22 local PCB files and their KiCad drill exports matched the four corner hole positions on each board. This covers eleven revisions and two roles per revision, for 88 corner locations. The following clearance observations are from B2-D. A nominal Ø3.00 shaft leaves only 0.10 mm per side. Offsetting one of four shafts by 0.25 mm produced interference on both B2-D board models. With a centred Ø6 washer the nearest solder mask opening is about 0.815 mm away at H2. An Ø8 washer would reach the board edge. Confirm tolerances, head and post dimensions, clearance to internal copper and access with the selected enclosure. The drawing is for comparison only.

Run these read-only checks with Python 3.10 or newer and the standard library.

~~~sh
python docs/b2/check_mounts.py
python docs/b2/test_mounts.py
~~~

The default run checks the drawing and B1 artwork. Local reviewers can pass `--b2 <review-root>` for B2-Z and B2-D, plus `--drills <flat-folder>` with the corresponding KiCad 9 metric `<board>-NPTH.drl` files for B1 and these two revisions. The separate option `--series <parent-folder>` reads the later candidates and their own drill exports as listed in `SERIES` in [the checker](check_mounts.py). B2-U, A02, A03 and A04 use different subdirectories. The checker rejects changed PCB file digests and only understands the format used for these snapshots. A skip is printed for every group left out.

## Earlier B2-D changes

| Position | EV and Station |
| --- | --- |
| J1, top | USB-C power input. The design calls for a 9 V, 3 A USB PD source. This rating describes the source capability. |
| J2, bottom | B2-Z uses Micro-B. B2-D uses a second USB-C marked **DIAG / DATA ONLY**. Its VBUS is sensed separately from system power. USB enumeration, recovery and software update still need implementation and bench tests. |
| D1 | Amber **PWR ERR** driven by a fault signal. It requires input power and the correct controller configuration. A dark LED cannot establish that the negotiated voltage or available current is adequate. |
| U6 | The Pico's own port is marked **NO USB**. Allow for a cover. |
| U3 | The PLC module is part of the design. EV uses I2PLCBMN-ISP-004-T and Station uses I2PLCBMN-ISE-004-T. Procurement and real link tests are pending. |

Reviewing the exported back legend caught a stale B2-Z revision on both B2-D boards. The local candidates now read **PILOTRA** and the correct role and **B2-D**. Of 30 outputs compared after stripping generation times, only the two back legends changed. No electrical or drill changes were made in this correction.

## Earlier B2-D findings

- KiCad 9.0.9 and [Physical Engineering 0.5.0-preview.3](https://github.com/openai/community-plugins/tree/a90599f63c069bc34bc3898c8c6ac907962a6961/plugins/physical-engineering) reported zero ERC, DRC, unconnected and schematic parity findings for the checked snapshots. The first localised run had a log parsing failure. Repeats used a temporary English KiCad profile. No rule exclusions were added.
- Independent B2-D copper reconstruction checked 840 EV and 939 Station connection nodes. No opens or shorts were observed in the exported geometry. This does not predict signal quality, USB impedance or powered behaviour.
- FreeCAD 26.3 and STEP checks found nominal model interference at four EV pins (J3, J4) and twelve Station pins (J3–J7). Check connector drawings, finished plated holes and physical gauges before changing drills. The nominal J2 to D5 gap in B2-D is 2.07 mm on both boards.
- Confirm 16 filled and capped Ø0.20 via-in-pad locations per board. Separately assess stencil coverage near the Pico pads, tenting and solder loss. Check CM4 connector placement and post-assembly, the USB differential stack-up and test fixture clearance.
- Earlier model corners exposed start-up, current sharing, thermal and control pilot risks. One model reached 4.74149 V against a 4.75 V target. One Station thermal case reached 90.66 °C against an 85 °C screening limit. These are model outputs. Harness identification alone also missed wiring permutations. Verify each conductor independently.
- No hardware, plugged-in USB, PLC link, real vehicle, charger or contactor was tested in this review. Station's two low-voltage outputs remain reserved. Do not connect these prototypes to high voltage or a vehicle.

Until the above work is closed, keep the boards and all exports under engineering review.
