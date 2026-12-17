# Pilot B1 bare board process and impedance data confirmation

PCB fab engineering department | 2026-12-15 | Low-voltage prototype feasibility review

Please first assess manufacturing capability and tolerances for the two low-voltage boards. This page is for manufacturability review only and does not authorize production.

## Reference data

| Item | Basis for this request |
| --- | --- |
| Under review | One B1 EVCC and one SECC design. Four layers, outline 164 × 114 mm. |
| Engineering assumptions | CAD board thickness 1.5642 mm. USB differential target 90 Ω, project range 81–99 Ω. |
| Points of attention | 11 vias of 0.20 mm per board marked as filled and capped, plus through-hole terminals. |

The original project rule checks pass. Some text is smaller than 6 mil and some outlines are thinner than 5 mil. The original USB calculation had 4/16 sets out of range; please recheck against your actual process.

## Please reply item by item

### P01 Actually available stackup

Please list the pressed dielectric, dielectric constant and test frequency, finished copper thickness of inner and outer layers, solder mask thickness and tolerance, and distinguish the thickness definitions for core, whole board and including solder mask.

Please attach a versioned production stackup and a finished board thickness tolerance table.

### P02 Differential impedance and acceptance method

Calculate the differential impedance for the available stackup, explaining trace width, spacing, etch deviation and solder mask effects. Can you commit to 81–99 Ω? If adjustments are needed, please provide the differences first.

Please attach the impedance calculation, test coupons, TDR acceptance and sampling method.

### P03 Hole processing and flatness

Please list finished hole diameter, plating, hole position and slot tolerances, confirm the filling, capping and dimple/protrusion acceptance values for the 0.20 mm vias, and the inspection method for finished terminal holes.

Please attach a drilling capability table, cross-sections and the flatness acceptance basis.

### P04 Manufacturing exceptions and changes

Can you build one board of each design? Please explain panelization, warpage, the electrical test method for 0.40 mm pitch, and the limits for 0.13 mm silkscreen text and 0.12 mm outlines. Please list any differences before making changes.

Please attach a DFM reply listed separately for the two boards, an exception list and version identification.

## Public references

[Terminal 1757242](https://www.phoenixcontact.com/en-us/products/pcb-header-mstba-25-2-g-508-1757242) · [Terminal 1757268](https://www.phoenixcontact.com/us/products/1757268/pdf) · [JST XH series](https://www.jst-mfg.com/product/pdf/eng/eXH.pdf)

Please state the product version, applicable conditions, document date and reply contact. Where no data is available, please say so. This request only confirms feasibility and does not authorize ordering, production, design changes or part substitution.
