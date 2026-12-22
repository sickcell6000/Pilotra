"""Negative checks for the B2 mechanical review. No external CAD tool required."""
from pathlib import Path
import csv
import runpy
import unittest

HERE = Path(__file__).resolve().parent
code = runpy.run_path(str(HERE / "check_mounts.py"))
drills = """M48
METRIC
T1C3.200
%
G90
T1
X4.0Y110.0
X160.0Y110.0
X4.0Y4.0
X160.0Y4.0
M30
"""


class MountTests(unittest.TestCase):
    def test_drawing(self):
        code["verify_svg"](HERE / "mounting.svg")

    def test_npth(self):
        code["verify_drill"](drills)
        for item in (drills.replace("3.200", "3.100"), drills.replace("G90", "G91"),
                     drills.replace("X4.0Y4.0", "X4.25Y4.0"), drills.replace("X4.0Y4.0", ""),
                     drills.replace("M30", "X4.0Y4.0\nM30"), drills.replace("METRIC", "INCH"),
                     drills.replace("M30", "Y4.0\nM30"), drills.replace("G90", "G90\nG91")):
            with self.assertRaises(ValueError):
                code["verify_drill"](item)

    def test_geometry(self):
        for side in ("EVCC", "SECC"):
            pcb = HERE.parents[1] / "cad" / side / ("B1-" + side + ".kicad_pcb")
            text = pcb.read_text(encoding="utf-8-sig")
            code["verify_board"](text)
            for token, change in (("(drill 3.2)", "(drill 3.3)"),
                                  ('"Reference" "H2"', '"Reference" "H8"'),
                                  ('"Reference" "H4"', '"Reference" "H1"')):
                self.assertIn(token, text)
                with self.assertRaises(ValueError):
                    code["verify_board"](text.replace(token, change))

    def test_history(self):
        with (HERE / "boards.csv").open(encoding="utf-8", newline="") as f:
            rows = list(csv.DictReader(f))
        self.assertEqual(len(rows), 22)
        self.assertEqual(len({row["pcb_sha256"] for row in rows}), 22)
        self.assertEqual({row["release"] for row in rows}, {"HOLD"})


if __name__ == "__main__":
    unittest.main()
