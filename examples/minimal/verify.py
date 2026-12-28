# SPDX-License-Identifier: Apache-2.0
"""Exercise the original firmware in unmodified SeedBench sessions without audio devices."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from hardware.board import Board
from hardware.session import Session

RENODE = ROOT / ".deps/renode_1.17.1-portable/renode.exe"
OUT = ROOT / "out/windows/demos"
PAIR = struct.Struct("<hh")
LATENCY = 96
BOARDS = ("seed3", "seed2-dfm")


def check(ok, detail):
    if not ok:
        raise ValueError(detail)


def controls(board):
    actions = [(None, None, 1000), ("gain", .25, 500), ("pedal", .25, 250),
               ("dial", 1, 375), ("dial", -1, 250), ("bypass", True, 8000),
               ("mute", True, 0), ("mute", False, 8000), ("bypass", False, 250),
               ("dial.push", True, 0), ("dial.push", False, 0)]
    rows = []
    for i, (control, value, level) in enumerate(actions):
        if control:
            board.schedule(control, value)
        pcm = board.exchange(PAIR.pack(8000, -8000) * 1024)
        out = board.outputs()
        check(pcm[-4*128:] == PAIR.pack(level, -level)*128, (control, PAIR.unpack(pcm[-4:])))
        check(out["signal"]["value"] == (level != 0), "Signal")
        check(out["bypassLED"]["value"] == (5 <= i <= 7), "Bypass LED")
        check(abs(out["pulse"]["duty"]-.5) < .02, "Pulse duty")
        rows.append([control, value, *PAIR.unpack(pcm[-4:]), out["bypassLED"]["value"]])
    return rows


def passthrough(board):
    pcm = b"".join(PAIR.pack(n-32768, 32767-n) for n in range(65536))
    padding = bytes(LATENCY*4)
    result = board.exchange(pcm + padding)
    check(result == padding + pcm, "Stereo ramp mismatch")
    return dict(exactStereoFrames=65536, latencyFrames=LATENCY)


def impulse(board, knob, amount, frames):
    board.schedule("gain", knob)
    board.schedule("pedal", amount)
    board.exchange(bytes(4*512))
    result = board.exchange(PAIR.pack(16000, -8000) + bytes((LATENCY+frames-1)*4))
    return list(PAIR.iter_unpack(result))[LATENCY:]


def lowpass(board):
    rows = []
    for cutoff in (.25, .5, .75):
        samples = impulse(board, cutoff, .5, 256)
        a = .01 + .94*cutoff
        for i, pair in enumerate(samples):
            for ch, level in enumerate((8000, -4000)):
                check(abs(pair[ch] - level*a*((1-a)**i)) <= 1.1, (i, ch, pair))
        # First and last bins of the measured impulse spectrum.
        dc = sum(x for x, _ in samples)/16000
        nyquist = sum((-1)**i*x for i, (x, _) in enumerate(samples))/16000
        check(abs(dc-.5) < .004 and abs(nyquist - .5*a/(2-a)) < .004, (dc, nyquist))
        rows.append(dict(cutoff=cutoff, first=samples[0], dc=dc, nyquist=nyquist))
    return rows


def echo(board):
    rows = []
    for knob, amount, lag in ((.5, 0, 8400), (0, .5, 2400)):
        samples = impulse(board, knob, amount, lag*2+256)
        peaks = {i: pair for i, pair in enumerate(samples) if pair != (0, 0)}
        check(set(peaks) == ({0, lag, lag*2} if amount else {0, lag}), list(peaks)[:10])
        check(peaks[0] == peaks[lag] == (8000, -4000), peaks)
        if amount:
            check(abs(peaks[lag*2][0]-3400) <= 1 and abs(peaks[lag*2][1]+1700) <= 1, peaks)
        rows.append(dict(time=knob, feedback=amount, peaks=peaks))
    return rows


def diagnostic(board):
    rows = []
    for a, b in ((.25, .75), (.75, .25), (0, 0), (1, 1)):
        board.schedule("gain", a)
        board.schedule("pedal", b)
        board.advance(10_000_000)
        out = board.outputs()
        states = [out[n]["value"] for n in ("bypassLED", "signal")]
        check(states == [a >= .5, b >= .5], states)
        rows.append([a, b, *states])
    return rows


CASES = dict(controls=controls, filter=lowpass, echo=echo, passthrough=passthrough, diagnostic=diagnostic)


def verify(name, board, renode, out):
    elf = out / "runtime" / (name + ".elf")
    sha = hashlib.sha256(elf.read_bytes()).hexdigest()
    check(sha == json.loads(elf.with_suffix(".json").read_bytes())["sha256"], "Digest")
    result = dict(board=board, example=name, sha256=sha)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        with Session(ROOT, renode, elf, board=board, workspace=tmp, profile=name=="filter") as session:
            b = Board(session, json.loads((ROOT/"hardware/example.json").read_bytes()))
            b.advance(200_000_000)
            if name != "diagnostic":
                session.align()
            result["measurements"] = CASES[name](b)
            h = session.health()
            result["health"] = h
            check(h["instructions"] and h["adc_words"] and not h["halted"], h)
            check(not any(h[k] for k in ("underruns", "overruns", "tx_errors", "rx_errors", "adc_errors")), h)
            if name == "diagnostic":
                check(h["slots"] == h["tx_words"] == h["rx_words"] == 0, h)
            else:
                check(h["tx_words"] == h["rx_words"] + 1 and h["slots"] == h["rx_words"] > 0, h)
        if name == "filter":
            report = session.profile_report()
            cpu = report["cpu"]
            metrics = {k: cpu[k] for k in ("callback_address", "counter_delta", "executed_instructions")}
            metrics.update(callbacks=len(cpu["callbacks"]), coverage=report["coverage"])
            check(metrics["callbacks"] and metrics["callback_address"] and not metrics["counter_delta"], metrics)
            result["profile"] = metrics
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=OUT)
    parser.add_argument("--renode", type=Path, default=RENODE)
    parser.add_argument("--board", choices=BOARDS)
    parser.add_argument("--example", choices=CASES)
    args = parser.parse_args()
    results = []
    for board in ([args.board] if args.board else BOARDS):
        for name in ([args.example] if args.example else CASES):
            print(board, name, flush=True)
            row = verify(name, board, args.renode.resolve(), args.out.resolve())
            results.append(row)
            print(json.dumps(row), flush=True)
    if not args.board and not args.example:
        (args.out/"verification.json").write_text(json.dumps(results, indent=2)+"\n", encoding="utf-8")

