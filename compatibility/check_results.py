"""Regression checks against the M19 evidence plus negative controls on isolated copies."""

from tempfile import TemporaryDirectory
from pathlib import Path
import json
import shutil
import hashlib
import unittest
from unittest.mock import patch

from catalog import ROOT, OUT
import evaluate


class Regression(unittest.TestCase):
    def test_reference(self):
        data = evaluate.read(ROOT / "out/M19-results.json")
        self.assertEqual(data["summary"]["runs"], 104)
        self.assertEqual(data["summary"]["coverage"], {"PASS": 27})
        self.assertEqual(
            data["summary"]["builds"],
            {"PASS": 48, "BUILD_BLOCKED": 6, "UNSUPPORTED": 4},
        )
        for key, row in data["builds"].items():
            with self.subTest(key=key):
                for board in evaluate.BOARDS:
                    result = evaluate.analyze(key, board)
                    self.assertEqual(result["status"], row["boards"][board]["status"])
                    self.assertEqual(result["metrics"], row["boards"][board]["metrics"])
                if row["status"] == "PASS":
                    self.assertTrue(
                        row["desktop"]["muted"] and row["desktop"]["stopped"]
                    )

    def test_negative_controls(self):
        for key, fault in [
            ("A02", "pcm"),
            ("A02", "dma"),
            ("X14", "uart"),
            ("D01", "sdram"),
            ("A02", "elf"),
        ]:
            with self.subTest(fault=fault), TemporaryDirectory() as tmp:
                root = Path(tmp)
                w = root / key / "seed3"
                w.mkdir(parents=True)
                src = OUT / key / "seed3"
                shutil.copyfile(src.parent / "build.json", w.parent / "build.json")
                for name in ("session.elf", "output.raw", "pattern.json"):
                    if (src / name).exists():
                        shutil.copyfile(src / name, w / name)
                run = evaluate.read(src / "run.json")
                if fault == "pcm":
                    # Recompute the integrity digest to test the independent waveform oracle.
                    data = bytearray((w / "output.raw").read_bytes())
                    data[1000] ^= 1
                    (w / "output.raw").write_bytes(data)
                    run["sha256"] = hashlib.sha256(data).hexdigest()
                elif fault == "dma":
                    run["end"]["rx_words"] -= 1
                elif fault == "uart":
                    wire = run["serial"]["spi1"]
                    run["serial"]["spi1"] = wire[:-2096] + wire[-4192:-2096]
                elif fault == "sdram":
                    pattern = evaluate.read(w / "pattern.json")
                    pattern["values"][-1] = 0
                    (w / "pattern.json").write_text(json.dumps(pattern))
                else:
                    (w / "session.elf").write_bytes(b"wrong image")
                (w / "run.json").write_text(json.dumps(run))
                with patch.object(evaluate, "OUT", root):
                    self.assertEqual(evaluate.analyze(key, "seed3")["status"], "FAIL")


if __name__ == "__main__":
    unittest.main()
