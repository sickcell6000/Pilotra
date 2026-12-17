# Pilotra

> **Pilotra** is a low-voltage, two-board EV-charging communication platform: **Pilotra EV** (vehicle side, EVCC) and **Pilotra Station** (charger side, SECC), plus **Pilotra Core**, a Rust implementation and offline model of both ends. The current hardware revision is codenamed *Pilot B1*. It grew out of the [HotWire](https://github.com/sickcell6000/HotWire) EV-charging security research. This repo holds the KiCad schematics and PCBs, the Rust code and the verification reports. Work in progress (status: HOLD). Not for fabrication, and never connect it to a real vehicle, charger or high voltage. License: GPL-3.0.
>
> Progress summary: [docs/pilot-b1-progress.md](https://github.com/sickcell6000/HotWire/blob/main/docs/pilot-b1-progress.md) in HotWire. Not included here: prebuilt Windows bundles, Rust source archives (the source is already in `model/`, `bench/` and the other folders), the Pico `.uf2` image, and vendor contacts and inquiry drafts. Where the docs say to unpack a bundle, use the source in this repo instead.
>
> The documentation and reports were translated from Chinese after the runs; the runs were not repeated. Checksum manifests were refreshed for the translated files. The original untranslated files that the runs produced, including logs from runs in folders with CJK names and spaces, are in this repository's first commit.

## Pilot B1 two-board communication controller

> **2026-12-15 Read this version first** [pyPLC normal charging and five-item prototype review](PARITY.md) · [Per-round report](reports/parity/Pilot-Parity.html) · [Sensing and communication waits](output/Pilot-Sampling.html) · [Sampling review](reports/parity/verification/TIMING.md) · [Cold start and load charts](output/Pilot-Power.html)
>
> The offline Rust model of both ends reproduces the tested decisions. Cross-platform checks and virtual-machine boot results do not mean a physical board is ready for use. Harness identification, power margin, PLC batch and manufacturing process all need further confirmation. **HOLD, prototype fabrication on hold.**

> **Historical comparison: default battery strategy and older offline tests** [Interaction log](reports/normal/Pilot-Normal.html) · [Verification notes and prototype gaps](NORMAL.md)
>
> 27 scenarios per protocol, five processing times, 270 runs in total, including scenarios that are expected to abort. Prototype status remains **HOLD**. This covers only general DC charging and simulated external authorization.

> **2026-12-15 Under engineering review** [Paper vs. prototype verification](Pilot-B1.html) · [Independent evidence review](assurance/README.md)
>
> The specifications and delivery definition below are design targets. There are no acceptance test records yet for a physical board, independent power-on boot, full-system update, physical PLC interoperability, or vehicle/charger experiments. The full pyPLC port is not finished. Do not treat the CAD, candidate parts lists, calculations or draft code in this directory as a release. The two reserved signals must not drive a load.
>
> B1 is not integrated with HotWire's attack code. The independent document review reads only synthetic examples and operates no physical equipment. Software state cannot prove that a charge was authorized or that energy transfer on the battery side has stopped.

**Work in progress. Do not send for manufacturing, connect to a vehicle or charger, or apply high voltage.** This directory is distinct from the A0 low-voltage experiment board. A0's J2/J3 are not compatible with this design. B1 targets two fully assembled boards, each with its own Linux, PLC and pilot circuitry, shipped with firmware and role configuration preinstalled. Engineering drawings or digital simulation alone cannot confirm that the finished product works.

| Item | EVCC (EV side) | SECC (charger side) |
|---|---|---|
| Host | Raspberry Pi CM4, 2 GB RAM, 16 GB eMMC | Separate CM4 of the same model |
| Sole operating power | USB-C PD fixed 9 V / 3 A | USB-C PD fixed 9 V / 3 A |
| On-board HomePlug Green PHY | I2PLCBMN-ISP-004-T, PEV version | I2PLCBMN-ISE-004-T, EVSE version |
| CP/PE | Signal lines of the EV-side vehicle inlet | Signal lines of the charger-side charging connector |
| Swappable harness | One each for CCS1 and CCS2 vehicle inlets | One each for CCS1 and CCS2 tethered connectors |
| Control Pilot | Detects the waveform and switches the EV-side load | Generates and measures the bipolar Control Pilot |
| Low-voltage signals | Harness identification and reporting | Harness identification and reporting, plus two independent normally-open signal contacts |

## Delivery definition

- The assembler should fit the CM4, preload the OS, the Rust application, the role and the small-controller firmware, verify the PLC module role and unique address, and then run a full-system test. Users should not need to take apart a TP-Link, run the main program on an external computer or do any soldering. The PLC module comes with vendor firmware and coupler; the host-updatable application is built separately.
- One USB-C power cable per board. Powered on alone, a board enters standby and self-test. Communication can be tested only once both ends are connected, the correct harness is fitted and the required peripheral reports are present. An ordinary 5 V USB supply cannot provide the power contract this design specifies.
- The CP and PE sensing terminals must be adjacent, one set for the EV-side harness and one for the charger-side harness. The main protective earth (PE), power lines and coil power do not pass through this board. Do not infer actual pin assignments from connector appearance or wire color. The physical mating parts of each harness must be approved against the full part numbers of the vehicle inlet and the charging connector.
- As required, the charger side reserves two low-voltage signals. Both default to open and stay unconnected until the legacy module's model, power, trigger polarity and power-up behavior have been verified. The DC 30 V / 10 A listed for the old board does not cover high-voltage DC charging. The controller does not handle high-voltage disconnection, safety interlocks, insulation monitoring or contactor driving.
- The SECC reserves a low-voltage synchronization reference for external equipment. USB-C does not provide mains phase. The vendor must explicitly confirm the synchronization conditions for the target DC use case and a mode without an external reference; until then, only lab model verification is done.

## References

[chargebyte module and isolation notes](https://chargebyte.com/products/controllers-modules/evse-controllers/plc-stamp-mini-2) · [Module datasheet §§8–12, 15](https://chargebyte.com/assets/downloads/datasheet_plcstampmini2_rev13-2.pdf) · [CP harness AN11](https://chargebyte.com/assets/downloads/an11_rev1-1718646332.pdf) · [TI pilot front end §§2.2.1–3](https://www.ti.com/lit/ug/tidufe6a/tidufe6a.pdf) · [CM4 hardware](https://datasheets.raspberrypi.com/cm4/cm4-datasheet.pdf) · [PD sink](https://www.infineon.com/assets/row/public/documents/24/49/infineon-cypd3176-24lqxq-datasheet-en.pdf) · [Relay load precautions](https://www.ia.omron.com/product/cautions/36/safety_precautions.html) · [IEC 61851-23](https://webstore.iec.ch/en/publication/32973) · [IEC 61851-24](https://webstore.iec.ch/en/publication/32582)
