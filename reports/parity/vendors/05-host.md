# Pilot B1 host connector power and temperature rise data confirmation

Taiwan Hirose and host carrier board engineering contact | 2026-12-15 | Low-voltage prototype feasibility review

Based on the actual mating conditions of the CM4 and the specified socket, please confirm the load it can carry and the situations that need verification.

## Reference data

| Item | Basis for this request |
| --- | --- |
| Socket | Hirose DF40C-100DS-0.4V(51), two per carrier board |
| 5 V input | Six contacts in parallel. The model covers 1.15 A, 2.35 A and 2.70 A. |
| 3.3 V output | Two contacts in parallel. The CM4 lists 300 mA each, 600 mA total limit. |

Screening at 0.3 A per contact, 2.35 A reaches about 0.392 A per contact even if shared evenly across all six. This is a model load; there is no physical board measurement or written rating for special conditions yet.

## Please reply item by item

### C01 Mating and rating conditions

Please confirm this socket's mating with the CM4002016, stack height, clearance and applicable revision. Under which contact combinations, ambient temperature and temperature rise conditions is the public 0.3 A rating defined?

Please attach the applicable part numbers, mating drawing, rating test conditions and derating curve.

### C02 Load on the six 5 V contacts

If the total host current is 1.15, 2.35 or 2.70 A, please state the applicable continuous current, short-term peak, duty cycle and the limits when other power contacts are used at the same time.

Please attach the allowed values and limits for this specific use, or state explicitly if no applicable data exists.

### C03 Resistance variation and uneven current sharing

Please provide the initial, post-mating-cycle and post-use resistance ranges and the variation between contacts in the same group. Please explain how the public 90 mΩ upper limit is measured and whether it can be used to assess actual DC current sharing.

Please attach the measurement points, test current, sample range and contact-to-contact variation.

### C04 How to measure the first article

Please explain how to accept the per-contact current, voltage drop and temperature rise of the six 5 V, two 3.3 V and return contacts. If the host manufacturer needs to be involved, please state which party confirms what.

Please attach the measurement and acceptance method, required fixtures and applicable temperature range.

## Public references

[Hirose product page](https://www.hirose.com/en/product/p/CL0684-4033-4-51) · [Specification document](https://www.hirose.com/product/download/?distributor=digikey&lang=en&num=DF40C-100DS-0.4V%2851%29&type=specSheet) · [CM4 datasheet](https://pip-assets.raspberrypi.com/categories/634-raspberry-pi-compute-module-4/documents/RP-008168-DS-4-cm4-datasheet.pdf#page=19) · [Hirose Taiwan](https://www.hirose.com/tw/about/)

Please state the product version, applicable conditions, document date and reply contact. Where no data is available, please say so. This request only confirms feasibility and does not authorize ordering, production, design changes or part substitution.
