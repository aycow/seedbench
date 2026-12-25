"""Compare fresh Renode launches with and without the optional observer."""
import json
from statistics import median
import time

from build import ROOT, digest
from run import OUT, artifact, execute
from profile_firmware import profile
from profiling.monitors import Monitor, commands, snapshots


def baseline(elf):
    monitor = [Monitor("result", {"instructions": "cpu ExecutedInstructions", "slots": "sai Slots"})]
    script = [f"$elf=@{elf.relative_to(ROOT).as_posix()}", "include @platforms/reset.resc",
              'emulation RunFor "0.200"', *commands(monitor)]
    start = time.perf_counter()
    trace = execute("baseline", script, timeout=120)
    elapsed = time.perf_counter() - start
    return dict(seconds=elapsed, **snapshots(trace, monitor)["result"])


def observed(elf):
    report = profile(elf, elf.with_suffix(".map"), 200)
    return dict(seconds=report["host_wall_seconds"], instructions=report["cpu"]["executed_instructions"],
                slots=report["devices"]["sai"]["slots"])


def main():
    elf = artifact("passthrough")
    runs = []
    for i in range(3):
        for operation in ((observed, baseline) if i % 2 else (baseline, observed)):
            run = dict(mode=operation.__name__, **operation(elf))
            print(run, flush=True)
            runs.append(run)
    medians = {mode: median(r["seconds"] for r in runs if r["mode"] == mode)
               for mode in ("baseline", "observed")}
    ratio = medians["observed"] / medians["baseline"]
    results = dict(virtual_ms=200, sha256=digest(elf), runs=runs, median_seconds=medians,
                   observed_over_baseline=ratio)
    (OUT / "overhead.json").write_text(json.dumps(results, indent=2) + "\n")
    print("Median host seconds", medians, f"ratio {ratio:.3f}")
    if not runs[0]["slots"] or len({(r["instructions"], r["slots"]) for r in runs}) != 1:
        raise ValueError("Execution counts differ. Inspect out/overhead.json")


if __name__ == "__main__":
    main()
