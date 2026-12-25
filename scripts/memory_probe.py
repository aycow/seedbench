"""Unpaced constant-block memory probe. No host PCM history or forced collections."""
import argparse
from collections import Counter
import json
import time
import psutil

from run import artifact, OUT, ROOT, RENODE
from hardware.session import Session


def processes(session):
    return psutil.Process(), psutil.Process(session.proc.pid)


def memory_row(session, procs):
    result = session.memory()
    for label, proc in zip(("python", "renode"), procs):
        info = proc.memory_info()
        result[label+"_rss"] = info.rss
        result[label+"_private"] = getattr(info, "private", None)
        result[label+"_threads"] = proc.num_threads()
        result[label+"_cpu_s"] = sum(proc.cpu_times()[:2])
    result["log_bytes"] = session.log.stat().st_size
    return result


def probe(args):
    with Session(ROOT, RENODE, artifact("passthrough"), profile=args.profile) as session:
        procs = processes(session)
        session.advance(200_000_000)
        session.align()
        data = bytes(args.frames*4)
        start = time.perf_counter()
        frames = 0
        with (OUT/("probe-"+args.label+".jsonl")).open("w") as output:
            for sec in range(args.seconds+1):
                while frames < sec*48000:
                    if any(session.exchange(data)):
                        raise ValueError("Nonzero output on silence")
                    frames += args.frames
                row = memory_row(session, procs)
                row.update(frames=frames, wall_s=time.perf_counter()-start)
                print(json.dumps(row), file=output, flush=True)
                if sec % 10 == 0:
                    print(sec, row, flush=True)
            print(session.stats())
    if args.profile:
        report = session.profile_report()
        with (OUT/"session.trace").open(encoding="utf-8-sig") as file:
            rows = Counter(line.partition(" ")[0] for line in file)
        summary = dict(coverage=report["coverage"], instructions=report["cpu"]["executed_instructions"],
                       delta=report["cpu"]["counter_delta"], trace_bytes=(OUT/"session.trace").stat().st_size,
                       rows=rows)
        if summary["delta"]:
            raise AssertionError("Profile counters disagree")
        (OUT/("probe-"+args.label+"-profile.json")).write_text(json.dumps(summary, indent=2)+"\n")
        print(summary)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("label", type=str)
    parser.add_argument("--seconds", type=int, default=90)
    parser.add_argument("--frames", type=int, default=512)
    parser.add_argument("--profile", action="store_true")
    args = parser.parse_args()
    if not args.label.isalnum() or not 1 <= args.frames <= 16384 or args.seconds < 1:
        parser.error("Expected alphanumeric label and positive duration and frame count")
    probe(args)
