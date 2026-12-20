"""Verify the Pilotra mounting drawing against the recorded KiCad 9 boards.

Read-only. Run python docs/b2/check_mounts.py from the checkout. Use
--b2 DIR for a separate local B2-Z / B2-D review tree, if available.
Only the KiCad formatting and metric Excellon dialect used in this review
are supported. An unknown board or drill export must be reviewed again.
"""
from argparse import ArgumentParser
from collections import Counter
from csv import DictReader
from hashlib import sha256
from pathlib import Path
import re
import xml.etree.ElementTree as ET

HERE = Path(__file__).resolve().parent
HOLES = {"H1": (4, 4), "H2": (160, 4), "H3": (4, 110), "H4": (160, 110)}
OUTLINE = [(1.6, 0), (162.4, 0), (164, 1.6), (164, 112.4),
           (162.4, 114), (1.6, 114), (0, 112.4), (0, 1.6)]
N = r"(-?\d+(?:\.\d+)?)"


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def point(pattern, data):
    result = re.search(pattern, data)
    require(result is not None, pattern)
    return tuple(map(float, result.groups()))


def verify_svg(path):
    svg = ET.parse(path).getroot()
    require([svg.get(k) for k in ("width", "height", "viewBox")] ==
            ["210mm", "297mm", "0 0 210 297"], "A4 scale")
    board = svg.find(".//*[@id='board']")
    require(board.get("transform") == "translate(23 72)", "frame")
    shape = board.find("./*[@id='outline']").get("d")
    vertices = re.findall(r"[ML]" + N + " " + N, shape)
    require([tuple(map(float, v)) for v in vertices] == OUTLINE and
            shape.endswith(" Z"), "drawing outline")
    for ref, pos in HOLES.items():
        group = board.find("./*[@id='" + ref + "']")
        require(point(r"^translate\(" + N + " " + N + r"\)$",
                      group.get("transform")) == pos, ref + " drawing centre")
        hole, = group.findall("{*}circle")
        require([float(hole.get(k)) for k in ("cx", "cy", "r")] ==
                [0, 0, 1.6], ref + " drawing diameter")
    require(len(board.findall(".//{*}circle")) == 4, "drawing count")
    require(svg.find(".//*[@d='M23 217H123 M23 213v8 M73 214v6 M123 213v8']")
            is not None, "100 mm calibration bar")


def verify_board(data):
    # KiCad 9 serializes each board item on a tab-indented block.
    items = re.findall(r"(?ms)^\t\((?:gr_\w+|footprint)\b.*?^\t\)$", data)
    edges, mounts = [], {}
    for item in items:
        if '(layer "Edge.Cuts")' in item:
            require(item.startswith("\t(gr_line"), "unexpected edge shape")
            edges.append(tuple(point(r"\(" + name + " " + N + " " + N + r"\)", item)
                               for name in ("start", "end")))
        if not item.startswith('\t(footprint "MountingHole:'):
            continue
        ref, = re.findall(r'\(property "Reference" "([^"]+)"', item)
        require(ref in HOLES and ref not in mounts, "unexpected or repeated " + ref)
        require(item.count("(pad ") == 1, ref + " pad count")
        prefix, pad = item.split("(pad ")
        require(re.match(r'"" np_thru_hole circle\s', pad), ref + " NPTH")
        require(point(r"\(at " + N + " " + N + r"\)", pad) == (0, 0), ref + " offset")
        require(point(r"\(drill " + N + r"\)", pad) == (3.2,), ref + " drill")
        require(point(r"\(size " + N + " " + N + r"\)", pad) == (3.2, 3.2),
                ref + " diameter")
        mounts[ref] = point(r"\(at " + N + " " + N + r"\)", prefix)
    require(len(edges) == 8, "expected eight chamfered outline edges")
    x0, y0 = [min(v) for v in zip(*(p for edge in edges for p in edge))]

    def local(xy):
        return round(xy[0] - x0, 6), round(xy[1] - y0, 6)

    actual = Counter(frozenset(map(local, e)) for e in edges)
    expected = Counter(frozenset(e) for e in zip(OUTLINE, OUTLINE[1:] + OUTLINE[:1]))
    require(actual == expected, "board edges")
    require({r: local(pos) for r, pos in mounts.items()} == HOLES, "mounting pattern")


def verify_drill(data):
    require("METRIC" in data and "G90" in data and "M30" in data,
            "expected absolute metric Excellon")
    tool, = re.findall(r"(?m)^(T\d+)C3\.200\s*$", data)
    section, = re.findall("(?ms)^" + tool + r"\n(.*?)(?=^T\d+$|^M30)", data)
    xy = re.findall("(?m)^X" + N + "Y" + N + "$", section)
    # KiCad drill origin is at the lower left, with Y increasing upwards.
    require(sorted((float(x), 114 - float(y)) for x, y in xy) ==
            sorted(HOLES.values()), "NPTH tool locations")


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--b2", type=Path, help="local B2 review directory")
    parser.add_argument("--drills", type=Path,
                        help="flat directory of <board>-NPTH.drl exports")
    args = parser.parse_args()
    verify_svg(HERE / "mounting.svg")
    with (HERE / "boards.csv").open(encoding="utf-8", newline="") as stream:
        rows = list(DictReader(stream))
    require([(r["revision"], r["role"]) for r in rows] ==
            [(v, s) for v in ("B1", "B2-Z", "B2-D") for s in ("EVCC", "SECC")],
            "review inventory")
    for row in rows:
        rev, side = row["revision"], row["role"]
        if rev != "B1" and args.b2 is None:
            continue
        label = ("B2" if rev == "B2-Z" else rev) + "-" + side
        if rev == "B1":
            folder = HERE.parents[1] / "cad"
        elif rev == "B2-Z":
            folder = args.b2 / "boards"
        else:
            folder = args.b2 / "B2-D" / "boards"
        pcb = (folder / side / (label + ".kicad_pcb")).read_bytes()
        verify_board(pcb.decode("utf-8-sig").replace("\r\n", "\n"))
        require(sha256(pcb).hexdigest() == row["pcb_sha256"], label + " revision changed")
        if args.drills:
            data = (args.drills / (label + "-NPTH.drl")).read_text(encoding="ascii")
            verify_drill(data)
        print(rev, side, "four NPTH locations and diameters verified",
              "(including drill export)" if args.drills else "(PCB only)")
    if args.b2 is None:
        print("Local B2 candidates skipped. Provide --b2 to include them.")
    print("Mechanical reference only. Fabrication remains on HOLD.")


if __name__ == "__main__":
    main()
