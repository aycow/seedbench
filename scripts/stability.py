"""Bounded synthetic duplex timing and residency study. No OS audio device."""
import argparse
from collections import deque
import json
import math
import time

from run import ROOT, RENODE, OUT, artifact, wav
from hardware.board import Board
from hardware.session import Session
from live.engine import Engine, RATE
from live.measurements import Timing, correlate
from memory_probe import processes, memory_row
from stream_bench import check, health, verify, distribution

clock = time.perf_counter_ns
IMPULSE = wav.PAIR.pack(16384, -8192)


def history_size(items):
    import sys
    return sys.getsizeof(items)+sum(sys.getsizeof(x) for x in items)


def measure(board, args, report, path):
    size = args.frames
    period = round(size*1e9/RATE)
    delay = 352 if args.target == "delay" else 96
    offset = (size//4-delay) % size
    if args.target == "reverb":
        for _ in range(5):
            board.exchange(bytes(65536))
    ref = board.exchange(IMPULSE+bytes(4*2047))
    check(not any(ref[:delay*4]), "Non-silent template prefix")
    template = memoryview(ref)[delay*4:delay*4+4*min(80, size//2)].cast("h")
    silence = bytes(size*4)
    marker = bytearray(silence)
    marker[offset*4:offset*4+4] = IMPULSE
    dest = bytearray(len(silence))
    session = board.session
    procs = processes(session)
    timing = {key: Timing() for key in ("host_interval_error", "callback", "worker_interval_error",
                                        "enqueue_to_worker", "worker_service")}
    occupancy = {key: [0]*(args.blocks+1) for key in ("input", "output")}
    previous = None
    next_sample = RATE*5
    rows = report["memory"] = []

    def sample(engine):
        row = memory_row(session, procs)
        row.update(frames=engine.produced, wall_s=(clock()-start)/1e9,
                   service_history_bytes=history_size(engine.service_ns),
                   event_history_bytes=history_size(board.events), pending_edges=len(board.pending),
                   input_overruns=engine.overruns, output_underruns=engine.underruns)
        rows.append(row)
        if len(rows) % 3 == 1:
            print(round(row["wall_s"], 2), "s RSS MiB", round(row["renode_rss"]/2**20),
                  "drops/gaps", engine.overruns, engine.underruns, flush=True)

    def worker(engine, arrival, begin, cost):
        nonlocal previous, next_sample
        timing["worker_service"].add(cost)
        timing["enqueue_to_worker"].add(begin-arrival)
        if previous is not None:
            timing["worker_interval_error"].add(abs(begin-previous-period))
        previous = begin
        if engine.produced >= next_sample:
            sample(engine)
            next_sample += RATE*5

    engine = Engine(board, size, size*args.blocks, size*args.prebuffer, synthetic=True,
                    measure=worker, adaptive=args.adaptive, monitor=args.monitor)
    if args.event_wait:
        engine.idle_wait = engine.stop_flag.wait
    report.update(ring_bytes=2*size*4*args.blocks, host_pcm_scratch_bytes=3*size*4,
                  socket_staging_bytes=2*size*4+24, timing_histogram_bytes=len(timing)*200001*4)
    t = clock()
    for _ in range(math.ceil(args.warm*RATE/size)):
        board.exchange(silence)
    report["warmup_s"] = (clock()-t)/1e9
    before = health(board)
    stride = math.ceil(RATE/4/size)
    total = math.ceil(args.seconds*RATE/size)
    pending = deque()
    expected = deque([bytes(4*delay)])
    first_play = previous_callback = None
    hits, submitted, mismatches, missing = [], 0, 0, 0
    start = clock()
    sample(engine)
    engine.muted = False
    engine.start()
    try:
        start = clock()
        for i in range(total):
            pulse = i % stride == 0 and i+2*stride < total
            source = marker if pulse else silence
            due = start+round(i*size*1e9/RATE)
            wait = due-clock()
            if wait > 0:
                time.sleep(wait/1e9)
            played, dropped = engine.played, engine.overruns
            now = clock()
            engine.callback(source, dest)
            timing["callback"].add(clock()-now)
            if previous_callback is not None:
                timing["host_interval_error"].add(abs(now-previous_callback-period))
            previous_callback = now
            for key in occupancy:
                occupancy[key][getattr(engine, key).used//size] += 1
            if engine.error:
                raise RuntimeError(engine.error)
            if pulse:
                submitted += 1
                if dropped == engine.overruns:
                    pending.append((now, i))
                else:
                    missing += 1
            if args.target == "passthrough" and dropped == engine.overruns:
                expected.append(source)
            if engine.played == played:
                continue
            if first_play is None:
                first_play = (now-start)/1e6
            if args.target == "passthrough":
                chunk = expected.popleft()
                if len(chunk) < len(dest):
                    chunk += expected.popleft()
                mismatches += int(dest != chunk[:len(dest)])
                if len(chunk) > len(dest):
                    expected.appendleft(chunk[len(dest):])
            if pending and any(dest):
                match = correlate(template, dest)
                if match:
                    score, frame = match
                    stamp, index = pending.popleft()
                    latency = (now-stamp)/1e6+(frame-offset)*1000/RATE
                    hits.append(dict(input_s=(stamp-start)/1e9, lag_ms=latency,
                                     frames=(i-index)*size+frame-offset, correlation=score))
        wait = start+total*size*1e9/RATE-clock()
        if wait > 0:
            time.sleep(wait/1e9)
        report["wall_s"] = (clock()-start)/1e9
    finally:
        engine.stop()
    sample(engine)
    after = health(board)
    steady = [x["lag_ms"] for x in hits if x["input_s"] >= 1]
    report.update(boot_instructions=before["instructions"], registers=after,
                  prebuffer_ms=first_play, first_marker=hits[0] if hits else None,
                  latency_ms=distribution(steady), markers=hits, impulses=submitted,
                  missing=missing+len(pending), mismatched_blocks=mismatches,
                  timing_ms={k:v.report() for k,v in timing.items()}, occupancy_blocks=occupancy,
                  telemetry=engine.telemetry(), virtual_audio_s=(after["slots"]-before["slots"])/96000)
    path.write_text(json.dumps(report, indent=2)+"\n")
    print(args.target, report["latency_ms"], report["telemetry"], "lost markers", report["missing"])
    check(steady and not mismatches and not pending, "Missing response or corrupt admitted stream")
    check(after["slots"]-before["slots"] == engine.produced*2, "Virtual slot mismatch")


def run(args):
    path = OUT/f"stability-{args.label}.json"
    report = dict(settings=vars(args), backend="synthetic")
    elf = artifact(args.target)
    t = clock()
    with Session(ROOT, RENODE, elf) as session:
        report["startup_s"] = (clock()-t)/1e9
        report["process"] = dict(popen_s=session.popen_s, first_output_s=session.first_output_s,
                                 ready_s=session.ready_s)
        board = Board(session, dict(version=1, controls=[]))
        t = clock()
        board.advance(200_000_000)
        session.align()
        report["boot_s"] = (clock()-t)/1e9
        report["boot_state"] = session.health()
        if args.timer:
            session.request_timer()
        verify(board, args.target)
        measure(board, args, report, path)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("label")
    parser.add_argument("--target", choices=["passthrough","delay","biquad","dsp","reverb"], default="passthrough")
    parser.add_argument("--frames", type=int, choices=[128,256,512,1024,2048,4096], default=512)
    parser.add_argument("--seconds", type=int, default=15)
    parser.add_argument("--warm", type=int, choices=range(1, 61), default=5, metavar="SECONDS")
    parser.add_argument("--blocks", type=int, default=16)
    parser.add_argument("--prebuffer", type=int, default=3)
    parser.add_argument("--adaptive", action="store_true")
    parser.add_argument("--event-wait", action="store_true", help="Reproduce M15 worker idle waiting")
    parser.add_argument("--monitor", action="store_true", help="Include live CPU and health polling")
    parser.add_argument("--timer", action="store_true", help="Request a 1 ms timer in Renode on recent Windows")
    options = parser.parse_args()
    if not options.label.isalnum() or not 3 <= options.seconds <= 3600:
        parser.error("Use an alphanumeric label and 3..3600 seconds")
    if options.blocks < 1 or options.blocks*options.frames > RATE*10 or not 1 <= options.prebuffer <= options.blocks:
        parser.error("Choose a positive prebuffer and ring size in blocks, up to ten seconds")
    run(options)
