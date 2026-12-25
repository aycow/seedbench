"""Synthetic full-duplex and capacity benchmarks on one real Renode session per ELF."""
import argparse
from collections import deque
import json
import math
from statistics import mean
import time

import psutil

from run import artifact, OUT, ROOT, RENODE, wav
from hardware.board import Board
from hardware.session import Session
from live.engine import Engine, RATE, SIZES
from check_profiles import check, check_response

TARGETS = ("passthrough", "half", "biquad", "delay", "reverb", "dsp")
clock = time.perf_counter
ZERO = bytes(4)


def distribution(values):
    data = sorted(values)
    if not data:
        return None
    result = {f"p{n}": data[math.ceil(len(data)*n/100)-1] for n in (1, 5, 50, 95, 99)}
    return dict(result, min=data[0], max=data[-1], mean=mean(data), samples=len(data))


class Resources:
    def __init__(self, session):
        self.processes = [psutil.Process(), psutil.Process(session.proc.pid)]
        self.peaks = [0, 0]
        self.start = self.cpu()
        self.sample()

    def cpu(self):
        return [sum(p.cpu_times()[:2]) for p in self.processes]

    def sample(self):
        self.peaks = [max(value, p.memory_info().rss) for value, p in zip(self.peaks, self.processes)]

    def finish(self, wall):
        self.sample()
        return {name: dict(cpu_one_core_pct=100*(end-start)/wall, peak_sampled_rss_bytes=peak)
                for name, end, start, peak in zip(("host", "renode"), self.cpu(), self.start, self.peaks)}


def health(board):
    s = board.session.stats()
    check(s["tx_words"] == s["rx_words"]+1 == s["slots"]+1, "DMA or slot deficit")
    check(not any(s[k] for k in ("underruns", "overruns", "tx_errors", "rx_errors")), "SAI/DMA error")
    return s


def verify(board, target):
    # Silence flushes the previous window's history. No generated output enters the ADC.
    board.exchange(ZERO*8192)
    stimulus = wav.PAIR.pack(16384, -8192)+ZERO*4095
    raw = board.exchange(stimulus)
    samples = list(wav.PAIR.iter_unpack(raw))
    if target in ("passthrough", "half", "delay"):
        latency = 352 if target == "delay" else 96
        expected = (8192, -4096) if target == "half" else (16384, -8192)
        check(samples == [(0, 0)]*latency+[expected]+[(0, 0)]*(4095-latency), "Impulse")
    if target in ("dsp", "biquad"):
        check_response(target, samples[:608])
    if target == "reverb":
        check(samples[96] == (8192, -4096) and samples[96+1153] == (-1024, 512),
              "Dry path or first reverb reflection")
    return next(i for i, pair in enumerate(samples) if any(pair))


def capacity(board, size, seconds, target):
    # Counter-coded stereo input permits a frame-by-frame continuity check.
    total = math.ceil(RATE*seconds/size)
    pattern = b"".join(wav.PAIR.pack(i-8192, 8000-i) for i in range(16384))
    data = (pattern * math.ceil(total*size/16384))[:total*size*4]
    board.exchange(ZERO*4096)
    windows, blocks, output = [], [], bytearray()
    measure = Resources(board.session)
    start = previous = clock()
    frames = 0
    for offset in range(0, len(data), size*4):
        before = clock()
        output.extend(board.exchange(data[offset:offset+size*4]))
        now = clock()
        frames += size
        blocks.append((now-before)*1000)
        if frames >= RATE//10:
            windows.append(frames / RATE / (now-previous))
            measure.sample()
            frames, previous = 0, now
    elapsed = clock()-start
    usage = measure.finish(elapsed)
    if target in ("passthrough", "half", "delay"):
        latency = 352 if target == "delay" else 96
        if target == "half":
            data = b"".join(wav.PAIR.pack(l//2, r//2) for l, r in wav.PAIR.iter_unpack(data))
        check(output == ZERO*latency + data[:-latency*4], "Inter-block discontinuity")
    return dict(frames=size, seconds=total*size/RATE, host_s=elapsed,
                audio_per_host_s=total*size/RATE/elapsed, short_window_x=distribution(windows),
                window_frames=math.ceil(4800/size)*size, exchange_ms=distribution(blocks),
                resources=usage, registers=health(board))


def synthetic(board, size, seconds, target, prebuffer, capacity):
    # Use the exact worker and callback ring operations with a deadline-driven
    # host substitute. Only the physical output attenuation is disabled.
    engine = Engine(board, size, capacity, prebuffer, synthetic=True)
    # Match the historical benchmark sample window. Live telemetry uses 2048.
    engine.service_ns = deque(maxlen=65536)
    engine.muted = False
    total = math.ceil(seconds*RATE/size)
    pattern = b"".join(wav.PAIR.pack(7000-i, i-8000) for i in range(16384))
    inputs = [pattern[i:i+size*4] for i in range(0, len(pattern), size*4)]
    dest = bytearray(size*4)
    for _ in range(5 if target == "reverb" else 1):
        tail = board.exchange(ZERO*16384)
    check(not any(tail[-4096:]), "Persistent tail before latency probe")
    accepted = deque([ZERO*96])
    repeated = pattern+pattern
    engine.start()
    callback_us, lateness, jitter, occupancy_in, occupancy_out = [], [], [], [], []
    first = None
    first_host_ms = None
    gap_blocks = 0
    mismatch = 0
    accepted_mismatch = 0
    period = size/RATE
    resources = Resources(board.session)
    start = prev = clock()
    try:
        for index in range(total):
            due = start + index*period
            wait = due-clock()
            if wait > 0:
                time.sleep(wait)
            now = clock()
            old = engine.played
            lost = engine.overruns
            block = inputs[index % len(inputs)]
            engine.callback(block, dest)
            end = clock()
            if target == "passthrough" and lost == engine.overruns:
                accepted.append(block)
            callback_us.append((end-now)*1e6)
            lateness.append((now-due)*1000)
            if index:
                jitter.append(abs(now-prev-period)*1000)
            prev = now
            occupancy_in.append(engine.input.used)
            occupancy_out.append(engine.output.used)
            if engine.played != old:
                if first is None and any(dest):
                    sub = next(i for i, p in enumerate(wav.PAIR.iter_unpack(dest)) if any(p))
                    first = index*size + sub
                    first_host_ms = (now-start+sub/RATE)*1000
                if target == "passthrough":
                    head = max(0, 96-old)
                    pos = (max(0, old-96) % 16384)*4
                    expected = ZERO*min(size, head) + repeated[pos:pos+max(0, size-head)*4]
                    mismatch += int(dest != expected)
                    # Compare against frames actually admitted, including after drops.
                    chunk = accepted.popleft()
                    while len(chunk) < len(dest):
                        chunk += accepted.popleft()
                    accepted_mismatch += int(dest != chunk[:len(dest)])
                    if len(chunk) > len(dest):
                        accepted.appendleft(chunk[len(dest):])
            elif first is not None:
                gap_blocks += 1
            if index % max(1, int(.25/period)) == 0:
                resources.sample()
                if engine.error:
                    raise RuntimeError(engine.error)
        wait = start + total*period-clock()
        if wait > 0:
            time.sleep(wait)
        elapsed = clock()-start
        telemetry = engine.telemetry()
        usage = resources.finish(elapsed)
    finally:
        engine.stop()
    check(first is not None, "No nonzero output from synthetic device")
    if target == "passthrough":
        check(not accepted_mismatch, "Incorrect DAC bytes in a delivered block")
    if target != "dsp":
        check(first % size == (352 if target == "delay" else 96) % size, "Unexpected signal offset")
    return dict(frames=size, capacity=capacity, prebuffer=prebuffer, duration_s=elapsed,
                resources=usage, telemetry=telemetry, first_signal_frames=first,
                first_signal_ms=1000*first/RATE, first_signal_host_ms=first_host_ms,
                delivered_mismatch_blocks=mismatch if target == "passthrough" else None,
                accepted_mismatch_blocks=accepted_mismatch if target == "passthrough" else None,
                gap_blocks=gap_blocks, callback_us=distribution(callback_us),
                jitter_abs_ms=distribution(jitter), wake_lateness_ms=distribution(lateness),
                late_periods=sum(t > period*1000 for t in lateness),
                input_occupancy=distribution(occupancy_in), output_occupancy=distribution(occupancy_out),
                worker_ms=distribution([v/1e6 for v in engine.service_ns]), registers=health(board))


def benchmark(target, sizes, args):
    elf = artifact(target)
    result = dict(firmware=target, backend="synthetic", profile=args.profile, tests=[])
    path = OUT / ("stream-"+target+("-profile" if args.profile else "")+args.suffix+".json")
    start = clock()
    with Session(ROOT, RENODE, elf, profile=args.profile) as session:
        board = Board(session, dict(version=1, controls=[]))
        result["startup_s"] = clock()-start
        start = clock()
        board.advance(200_000_000)
        session.align()
        result["boot_200ms_s"] = clock()-start
        result["first_nonzero_dac_frame"] = verify(board, target)
        start = clock()
        for _ in range(48):
            board.exchange(ZERO*1000)
        result["warm_second_s"] = clock()-start
        print(target, "startup, boot, warm", result["startup_s"], result["boot_200ms_s"],
              result["warm_second_s"], flush=True)
        for size in sizes:
            run = capacity(board, size, args.seconds, target)
            print(size, "capacity", round(run["audio_per_host_s"], 3), flush=True)
            if args.paced:
                duration = args.soak if size == args.soak_size and target == "passthrough" else args.paced
                stream = synthetic(board, size, duration, target, args.prebuffer_blocks*size,
                                   args.ring_blocks*size)
                run["synthetic"] = stream
                print(size, "stream", stream["telemetry"], flush=True)
            result["tests"].append(run)
            path.write_text(json.dumps(result, indent=2)+"\n")
    if args.profile:
        trace = OUT / "session.trace"
        with trace.open(encoding="utf-8-sig") as file:
            first = file.readline().split()
        check(first[0] == "cpu" and first[1] == first[2], "Profile count mismatch")
        result["trace_bytes"] = trace.stat().st_size
        path.write_text(json.dumps(result, indent=2)+"\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--targets", nargs="+", choices=TARGETS, default=list(TARGETS))
    parser.add_argument("--sizes", nargs="+", type=int, choices=SIZES)
    parser.add_argument("--seconds", type=int, default=3, help="unpaced virtual seconds per size")
    parser.add_argument("--paced", type=int, default=3, help="callback seconds, zero disables")
    parser.add_argument("--soak", type=int, default=60)
    parser.add_argument("--soak-size", type=int, default=1024, choices=SIZES)
    parser.add_argument("--ring-blocks", type=int, default=16)
    parser.add_argument("--prebuffer-blocks", type=int, default=4)
    parser.add_argument("--profile", action="store_true")
    parser.add_argument("--suffix", default="", help="Optional alphanumeric report label")
    args = parser.parse_args()
    if args.suffix:
        if not args.suffix.isalnum():
            parser.error("Use only letters or digits in --suffix")
        args.suffix = "-"+args.suffix
    if min(args.seconds, args.soak) < 1 or args.paced < 0:
        parser.error("Expected positive durations or --paced 0")
    for target in args.targets:
        benchmark(target, args.sizes or (SIZES if target == "passthrough" else [1024]), args)
