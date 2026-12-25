"""Build the polling example locally and exercise both virtual board revisions."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

SOURCE = Path(__file__).resolve().parent
ROOT = SOURCE.parents[1]
WORK = ROOT / "out/seedbench/diagnostic"
sys.path[:0] = [str(ROOT), str(ROOT / "scripts")]

from build import LIB, RENODE, REV, digest, output
from hardware.board import Board
from hardware.session import Session
from scripts.check_elf import inspect


def compile_example():
    if os.name == "nt":
        shell = Path(shutil.which("git")).parents[1] / "usr/bin"
        if shell.is_dir():
            os.environ["PATH"] = str(shell) + os.pathsep + os.environ["PATH"]
    if (
        output("git", "rev-parse", "HEAD", cwd=LIB) != REV
        or not (LIB / "build/libdaisy.a").is_file()
    ):
        raise RuntimeError(
            "Run bootstrap and build controls with pinned libDaisy first"
        )
    if "10.2.1 20201103" not in output("arm-none-eabi-g++", "--version"):
        raise RuntimeError("Expected GNU Arm 10-2020-q4-major")
    for name in ("main.cpp", "Makefile"):
        shutil.copyfile(SOURCE / name, WORK / name)
    subprocess.run(["make", "-s", "all"], cwd=WORK, check=True, timeout=120)
    elf = WORK / "build/diagnostic.elf"
    inspect(elf.read_bytes())
    symbols = output("arm-none-eabi-nm", elf)
    if any(prefix in symbols for prefix in ("USBD_", "USBH_", "HAL_PCD", "HAL_HCD")):
        raise ValueError("Unexpected linked USB routines")
    return elf


def exercise(elf, revision):
    panel = json.loads((SOURCE / "panel.json").read_bytes())
    steps = []
    with Session(
        ROOT, RENODE, elf, workspace=WORK / revision, board=revision
    ) as session:
        board = Board(session, panel)
        for control, value, signal, forced in [
            (None, None, False, False),
            ("level", 0.55, True, False),
            ("threshold", 1, False, False),
            ("threshold", -1, True, False),
            ("threshold", 2, False, False),
            ("threshold.push", True, True, False),
            ("threshold.push", False, True, False),
            ("scale", 0.2, False, False),
            ("force", True, True, True),
            ("inhibit", True, False, True),
            ("inhibit", False, True, True),
            ("force", False, False, False),
        ]:
            if control is not None:
                board.schedule(control, value)
            board.advance(250_000_000 if control is None else 40_000_000)
            readings = {k: v["value"] for k, v in board.outputs().items()}
            expected = {"signal": signal, "forced": forced}
            steps.append(
                {
                    "time_ns": session.now,
                    "input": control,
                    "value": value,
                    "expected": expected,
                    "observed": readings,
                    "ok": all(readings[k] == v for k, v in expected.items()),
                }
            )
        stats = session.stats()
    checks = {
        "outputs": all(step["ok"] for step in steps),
        "heartbeat": {step["observed"]["heartbeat"] for step in steps} == {False, True},
        "adc": stats["adc_words"] > 0 and stats["adc_errors"] == 0,
        "execution": stats["instructions"] > 0,
        "no_audio": stats["tx_words"] == stats["rx_words"] == stats["slots"] == 0,
    }
    return dict(
        board=revision,
        passed=all(checks.values()),
        checks=checks,
        stats=stats,
        observations=steps,
    )


def main():
    WORK.mkdir(parents=True, exist_ok=True)
    elf = compile_example()
    results = [exercise(elf, board) for board in ("seed3", "seed2-dfm")]
    report = {
        "elf_sha256": digest(elf),
        "libDaisy": REV,
        "sources": {
            f: digest(SOURCE / f)
            for f in ("main.cpp", "Makefile", "panel.json", "run.py")
        },
        "results": results,
    }
    (WORK / "results.json").write_text(
        json.dumps(report, indent=2) + "\n", encoding="utf-8"
    )
    for result in results:
        print(result["board"], result["checks"])
    if not all(r["passed"] for r in results):
        raise SystemExit("Diagnostic failed. See out/seedbench/diagnostic/results.json")


if __name__ == "__main__":
    main()
