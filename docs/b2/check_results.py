"""Check internal consistency of the numerical extracts, using Python 3.10+.

There is no CAD or waveform solver here. The purpose is to check row coverage,
sums and arithmetic on the public review branch. No device access.
"""
import csv
from decimal import Decimal as D
from itertools import product
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROLES = ("EVCC", "SECC")


def table(name):
    with (HERE / (name + ".csv")).open(encoding="utf-8-sig", newline="") as f:
        result = list(csv.DictReader(f))
    assert result and all(None not in r and None not in r.values() for r in result), name
    return result


def indexed(rows, keys, domain):
    values = {tuple(row[k] for k in keys): row for row in rows}
    assert len(rows) == len(values) and set(values) == set(domain), keys
    return values


def boards():
    files = table("boards")
    rev = [r for r in files if r["revision"] == "B2-U-A04"]
    ref = indexed(rev, ["role"], product(ROLES))
    b = indexed(table("a04-checks"), ["role"], product(ROLES))
    for i, role in enumerate(ROLES):
        r = b[role,]
        assert r["pcb_sha256"] == ref[role,]["pcb_sha256"]
        assert r["plc"] == ("I2PLCBMN-ISP-004-T", "I2PLCBMN-ISE-004-T")[i]
        assert r["decision"] == ref[role,]["release"] == "HOLD"
        assert all(int(r[k]) == 0 for k in (
            "erc", "drc", "refill_drc", "unrouted", "schematic_mismatch"
        ))
        assert int(r["components"]) == (205, 241)[i]
        assert int(r["test_points"]) == (30, 33)[i]
        assert int(r["fill_capped"]) == 16 and int(r["vias"]) == (407, 447)[i]
        gap = D(r["min_domain_mm"]) - D(r["domain_target_mm"])
        assert gap == D(r["domain_spare_mm"]) == (D("0.1"), D(0))[i]


def thermal():
    rows = indexed(table("a04-thermal"), ["role", "layout", "ambient"],
                   product(ROLES, ["1", "4", "6", "9"], ["25", "40"]))
    for (role, layout, ambient), r in rows.items():
        cold = rows[role, layout, "25"]
        assert (r["power"], r["coupling"], r["losses"], r["pin_screen"]) == (
            "5.75", "high", "budget", "1"
        )
        for key in ("host_C", "plc_C"):
            assert D(r[key]) - D(cold[key]) == D(ambient) - 25
        assert D(r["host_C"]) + D(r["delta85_K"]) == 85
        assert (D(r["delta85_K"]) > 0) == (ambient == "25" and layout in {"1", "4"})
    for role in ROLES:
        for ambient in ("25", "40"):
            t = [D(rows[role, n, ambient]["host_C"]) for n in ("1", "4", "6", "9")]
            assert t[0] < t[1] < t[2] < t[3]


def copper():
    names = ["net", "version", "temperature_C", "foil_um", "wall_um"]
    grid = product(["VP12", "VN12"], ["A03", "A04"], ["20", "65"], ["18", "35"], ["15", "20", "25"])
    rows = indexed(table("a04-dc"), names, grid)
    for (net, version, temp, foil, wall), r in rows.items():
        total = D(r["total_mohm"])
        subtotal = sum(D(r[k]) for k in ("barrel_mohm", "trace_mohm", "In2_mohm"))
        assert abs(total - subtotal) <= D("0.000002")
        assert abs(total / 4 - D(r["mV_at_250mA"])) <= D("0.000001")
        assert 0 < D(r["lower_mesh_mohm"]) <= total <= D(r["upper_mesh_mohm"])
        if version == "A04":
            old = rows[net, "A03", temp, foil, wall]
            assert D(r["upper_mesh_mohm"]) < D(old["lower_mesh_mohm"])


def acquisition():
    phases = table("a03-acquisition")
    keys = {(r["port"], r["state"], r["role"]) for r in table("a03-signal-check")}
    indexed(phases, ["profile", "level", "role"], keys)
    assert sorted(int(r["signal"]) for r in phases) == list(range(40))
    for r in phases:
        assert (r["first_windows"], r["first_excluded"], r["offsets"]) == ("192", "48", "24000")
        assert r["revised_rejects"] == r["new_offset_rejects"] == "0"
        assert 0 <= int(r["original_rejects"]) <= int(r["first_excluded"])
        assert 0 <= int(r["old_offset_rejects"]) <= int(r["marked"]) <= int(r["offsets"])
    for level, expected in [("B", 718), ("C", 728)]:
        assert sum(int(r["original_rejects"]) for r in phases if r["level"] == level) == expected
    assert sum(int(r["old_offset_rejects"]) for r in phases) == 6276
    assert sum(int(r["marked"]) for r in phases) == 132995


def replay():
    groups = table("a03-loop")
    assert [r["batch"] for r in groups] == ["protocol", "load", "sample", "report", "all"]
    total = groups[-1]
    for key in total.keys() - {"batch"}:
        agg = max if key.startswith("max_") else sum
        assert int(total[key]) == agg(int(r[key]) for r in groups[:-1]), key
    for r in groups:
        assert r["released"] == r["output_off"] == r["scenarios"]
        assert int(r["docs"]) == 2 * (int(r["turns"]) + int(r["unprocessed"]))
        assert int(r["normal_with_shape_review"]) <= min(int(r["normal"]), int(r["shape_review"]))
    assert [int(r["scenarios"]) for r in groups] == [1584, 648, 96, 100, 2428]
    assert (total["normal"], total["shape_review"], total["normal_with_shape_review"]) == (
        "1228", "288", "192"
    )
    assert (total["docs"], total["unprocessed"], total["transition"]) == ("325320", "48", "8560")


def terminal():
    conditions = ("01", "17", "20", "23", "24") + tuple(str(x) for x in range(25, 33))
    data = indexed(table("a03-terminal"), ["case"], product(["DA03H" + i for i in conditions]))
    assert sum(int(r["old_n"]) > 0 for r in data.values()) == 12
    assert sum(int(r["new_n"]) for r in data.values()) == 3
    for (key,), r in data.items():
        assert len(r["origins"].split("|")) == int(r["old_n"]) + int(r["new_n"]) > 0
        assert r["decisions"] == ("out" if key == "DA03H24" else "inside")
        for col in ("B_high_min_V", "C_high_min_V", "B_rise_center_us", "C_rise_center_us",
                    "C_fall_center_us", "margin_us"):
            assert D(r[col + "_min"]) <= D(r[col + "_max"])
        assert (D(r["margin_us_min"]) > 0) == (r["decisions"] == "inside")
    assert D(data["DA03H24",]["C_rise_center_us_min"]) > 7
    mixed = data["DA03H32",]
    assert (mixed["old_n"], mixed["new_n"]) == ("0", "2")
    assert D(mixed["C_rise_center_us_max"]) - D(mixed["C_rise_center_us_min"]) < D("0.00005")
    samples = table("a03-resampling")
    by = indexed(samples, ["step_ns", "role", "stride"], (
        (str(step), role, str(1 << i))
        for step, role in product((13, 28), ROLES)
        for i in range(7 if step == 13 else 6)
    ))
    for (step, role, stride), r in by.items():
        assert r["exports"] == stride and int(r["samples"]) == (495114 if step == "13" else 232312)
        assert int(r["positive"]) <= int(r["review"]) <= int(stride)
        assert int(r["positive"]) <= int(r["pulses"]) == 4
        assert not any(int(r[k]) for k in ("C", "steady", "tp19", "tp22"))
        assert D(r["longest_ns"]) == D(step) * D(stride)
    assert [sum(int(r[k]) for r in samples) for k in ("exports", "review", "positive", "pulses")] == [
        380, 320, 74, 104
    ]
    assert all(by["13", role, "16"]["positive"] == "3" for role in ROLES)


def proximity():
    caps = ("1000", "680", "560", "470", "330")
    filters = indexed(table("a04-filters"), ["c32_pF"], product(caps))
    widths = ("-1", "0", "2", "6", "12", "25", "50", "100", "250")
    contacts = indexed(table("a04-contacts"), ["c32_pF", "width_us"], product(caps, widths))
    for (cap, width), row in contacts.items():
        old = contacts["1000", width]
        assert row["trials"] == old["trials"]
        assert 0 <= int(row["observed"]) <= int(row["trials"])
        if width != "0":
            assert 0 <= int(row["before"]) <= int(row["observed"])
        assert int(row["observed"]) - int(old["observed"]) == int(row["gained"]) - int(row["lost"])
    previous = D("-1")
    candidates = []
    for cap in caps:
        r = filters[cap,]
        assert r["p5_nF"] == "10" and (r["evcc_original"] == "1") == (cap == "1000")
        assert (r["swing_unknown_24000"], r["swing_unknown_72000"]) == (
            ("191", "584") if cap == "1000" else ("0", "0")
        )
        assert (r["droop12_supply_6000"], r["high12_supply_6000"]) == ("5280", "1255")
        assert D(r["gain_10k_dB"]) > previous
        previous = D(r["gain_10k_dB"])
        for width in ("2", "6", "12"):
            ev = contacts[cap, width]
            assert int(r["short" + width + "_contact_" + ev["trials"]]) == int(ev["observed"])
        if contacts[cap, "12"]["observed"] == "8064":
            candidates.append(cap)
    assert candidates == ["470", "330"]
    assert [int(contacts[c, "12"]["before"]) for c in ("1000", "470", "330")] == [4734, 7414, 7963]
    assert filters["470",]["swing_vref_error_24000"] == "6240"


def main():
    if not __debug__:
        raise RuntimeError("Run Python without -O")
    boards()
    thermal()
    copper()
    acquisition()
    replay()
    terminal()
    proximity()
    print("Public extracts agree. Fabrication status remains HOLD.")


if __name__ == "__main__":
    main()
