# Pilot B1 PLC module data confirmation

chargebyte or authorized distributor | 2026-12-15 | Low-voltage prototype feasibility review

Please confirm the versions actually supplied for the EV side and the charger side, and the synchronization conditions required for pure DC equipment.

## Reference data

| Item | Basis for this request |
| --- | --- |
| EV side (EVCC) | I2PLCBMN-ISP-004-T (PEV, SPI) |
| Charger side (SECC) | I2PLCBMN-ISE-004-T (EVSE, SPI) |
| Public documents | -004 corresponds to firmware 1.2.5. -T is 20 pieces per reel; minimum order quantity to be confirmed. |

The datasheet only describes general coexistence scenarios. The nominal values of the coupling components cannot be used directly as the equivalent load of the whole module.

## Please reply item by item

### M01 Actual delivered version

Please list the orderable part numbers, hardware revision, factory firmware and configuration file version for each. Can both be shipped directly in the roles above?

Please attach a version statement, sample labels or batch documents.

### M02 Synchronization conditions for pure DC equipment

Without an AC zero-crossing reference on the charger side, does the quoted version support the specified DC use case? Please list the coexistence conditions, limitations and whether a separate external reference is required.

Please attach a written answer or application document that applies to the quoted version.

### M03 Load and power data

Please provide the module's equivalent load or impedance curve at the CP terminal, with measurement frequency and tolerance, and list the start-up and transmit peaks and durations on the 3.3 V supply.

Please attach the test conditions, guaranteed limits or measured ranges.

### M04 Supply and process constraints

Please provide sample availability, minimum order quantity, lead time, supply status, change notices, and the storage, reflow and rework limits for the batch.

Please attach supply and process documents with their validity period.

## Public references

[Module datasheet §12–15](https://chargebyte.com/assets/downloads/datasheet_plcstampmini2_rev13-2.pdf) · [Version change notice §3.5](https://chargebyte.com/assets/downloads/pcn---plc-stamp-mini-2---introducing-version-004_v1.1-1601374339.pdf)

Please state the product version, applicable conditions, document date and reply contact. Where no data is available, please say so. This request only confirms feasibility and does not authorize ordering, production, design changes or part substitution.
