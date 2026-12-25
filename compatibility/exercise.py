"""Bounded, muted ARM runs using the production Session and Board."""

import sys, time, os, json, hashlib, shutil, argparse, traceback
from concurrent.futures import ThreadPoolExecutor
from catalog import ROOT, OUT, CASES, VARIANTS, image
from fixtures import controls, project

sys.path[:0] = [str(ROOT), str(ROOT / "scripts")]
from build import RENODE
from check_elf import inspect
from hardware.session import Session
from hardware.board import Board
import numpy as np


def stimulus(k, n):
    t = np.arange(n) / 48000
    pcm = np.zeros((n, 2), dtype="<i2")
    if k in ("A02", "E01"):
        pcm[:] = np.random.default_rng(184).integers(-21000, 21000, size=(n, 2))
    elif k.startswith(("C", "X", "D")) and k not in ("X12", "X05"):
        m = min(n, 201000 if k == "X08" else 14000)
        pcm[:m, 0] = np.rint(9000 * np.sin(2 * np.pi * 250 * t[:m]))
        pcm[:m, 1] = np.rint(5000 * np.sin(2 * np.pi * 375 * t[:m]))
        if n > 6000:
            pcm[6000, 0] = 20000
    return pcm


def play(s, k, b, w, r):
    if k in (
        "A01",
        "A03",
        "A04",
        "A05",
        "A06",
        "A07",
        "A08",
        "E03",
        "X01",
        "X02",
        "X14",
    ):
        states = []

        def step(ms, ctl=None, val=None):
            if ctl:
                b.schedule(ctl, val)
            b.advance(ms * 1000000)
            states.append(b.outputs())

        if k == "A04":
            step(1)
            step(2, "press", True)
            step(30)
            step(30, "press", False)
        elif k == "A03":
            step(30)
            step(30, "knob6", 1)
            step(30, "knob6", 0)
        elif k in ("A05", "X02"):
            step(10)
            step(36, "dial", 1)
            step(36, "dial", -1)
        elif k in ("A01", "A07", "E03"):
            for _ in range(4 if k == "E03" else 11):
                step(34 if k == "E03" else 100)
        else:
            if k == "X14":
                step(220)
                r["initial_spi_bytes"] = len(s.serial_prefix()["spi1"]) // 2
                for packet in (b"\x01\x02\x03\x04", b"\x04\x03\x02\x01"):
                    for value in packet:
                        s.receive_uart(value)
                        step(1)
                    step(160)
            else:
                step(500)
            r["serial"] = s.serial_prefix()
        r["observations"] = states
        return
    for i in range(196 if k in ("D03", "C01") else 16):
        a = s.health()
        if a["slots"] or a["halted"] or a["exception"] == 3:
            break
        b.advance(50000000)
    r["before"] = s.health()
    if not r["before"]["slots"]:
        return
    s.align()
    count = {
        "B02": 80000,
        "B04": 97000,
        "B05": 81000,
        "B06": 20000,
        "B07": 82000,
        "B08": 16000,
        "D01": 512,
        "D02": 48000,
        "C02": 52000,
        "D03": 24000,
        "X08": 265000,
        "X10": 32000,
        "X07": 32000,
        "X05": 24000,
    }.get(k, 18000 if b.controls else 8192)
    raw = stimulus(k, count)
    captures = []
    for i in range(0, count, 2000):
        if "right" in b.controls and i in (4000, 8000):
            b.schedule(
                "left" if k in ("X03", "C03", "C05", "X08") else "right", i == 4000
            )
        if k == "X08" and i in (10000, 14000):
            b.schedule("right", i == 10000)
        if k == "D03" and i in (2000, 6000, 10000, 14000):
            b.schedule("record", i in (2000, 10000))
        if k == "X05" and i in (2000, 6000, 12000, 16000):
            b.schedule("kick" if i < 10000 else "snare", i in (2000, 12000))
        if k == "X12" and i == 8000:
            b.schedule("knob0", 0.97)
        captures.append(b.exchange(raw[i : i + 2000].tobytes()))
        if i in (0, 6000, 12000):
            r.setdefault("observations", []).append(b.outputs())
    data = b"".join(captures)
    (w / "output.raw").write_bytes(data)
    r.update(
        frames=count,
        sha256=hashlib.sha256(data).hexdigest(),
        peak=int(np.max(np.abs(np.frombuffer(data, "<i2").astype(int)))),
    )


def run(pair):
    key, board = pair
    k = VARIANTS.get(key, key)
    w = OUT / key / board
    w.mkdir(exist_ok=True, parents=True)
    info = json.loads((w.parent / "build.json").read_bytes())
    if info["status"] != "built":
        return
    t = time.monotonic()
    result = dict(key=key, board=board)
    try:
        elf = image(key)
        data = elf.read_bytes()
        assert info["sha256"] == inspect(data)["sha256"]
        (w / "output.raw").unlink(missing_ok=True)
        with Session(
            ROOT,
            RENODE,
            elf,
            workspace=w,
            board=board,
            serial_probe=k in ("A08", "X01", "A06", "X14"),
        ) as s:
            b = Board(s, controls(k))
            b.advance(200000000)
            result["boot"] = s.health()
            play(s, k, b, w, result)
            result["end"] = s.health()
        assert (w / "session.elf").read_bytes() == data
        if board == "seed3":
            dest = OUT / key / info["elf"]
            shutil.copyfile(elf, dest)
            (w.parent / "project.daisy").write_text(
                json.dumps(project(k, info), indent=2)
            )
    except Exception as err:
        result["error"] = (
            type(err).__name__ + ": " + str(err).split(", inspect")[0][:180]
        )
        (w / "error.log").write_text(traceback.format_exc())
    result["seconds"] = round(time.monotonic() - t, 2)
    (w / "run.json").write_text(json.dumps(result, indent=2))
    end = result.get("end", {})
    print(
        key,
        board,
        result.get("error", ""),
        hex(end.get("pc", 0)),
        end.get("slots"),
        result.get("peak"),
        result["seconds"],
        flush=True,
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("keys", nargs="*")
    p.add_argument("--jobs", type=int, default=2)
    p.add_argument("--board", choices=["seed3", "seed2-dfm", "both"], default="both")
    a = p.parse_args()
    pairs = [
        (key, board)
        for board in (["seed3", "seed2-dfm"] if a.board == "both" else [a.board])
        for key in (a.keys or [*CASES, *VARIANTS])
    ]
    with ThreadPoolExecutor(a.jobs) as pool:
        jobs = []
        for pair in pairs:
            jobs.append(pool.submit(run, pair))
            time.sleep(0.27)
        for job in jobs:
            job.result()
