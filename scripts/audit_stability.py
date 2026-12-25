"""Independently check saved synthetic frame accounting, probes and a host latency goal."""
import argparse
import json
import math
from pathlib import Path


def audit(data, limit_ms=50):
    def require(condition, message):
        if not condition:
            raise ValueError(message)

    require(data["backend"] == "synthetic" and math.isfinite(limit_ms) and limit_ms > 0,
            "Expected a synthetic report and positive finite latency limit")
    cfg, t, reg = data["settings"], data["telemetry"], data["registers"]
    n = cfg["frames"]
    calls = t["callbacks"]
    require(calls == math.ceil(cfg["seconds"]*48000/n), "Incomplete callback schedule")
    require(not t["error"] and not t["invalid_sizes"] and not data["mismatched_blocks"],
            "Worker, callback or admitted PCM failure")
    rendered, played = t["rendered_frames"], t["played_frames"]
    require((calls-t["input_overruns"])*n == rendered+t["input_frames"], "Input frame balance")
    require(rendered == played+t["output_frames"] and played == (calls-t["silent_blocks"])*n,
            "Output frame balance")
    for side in ("input", "output"):
        hist = data["occupancy_blocks"][side]
        require(len(hist) == cfg["blocks"]+1 and sum(hist) == calls and min(hist) >= 0,
                f"Invalid {side} occupancy histogram")
        # The peak is sampled during callbacks. The worker can finish a
        # block after the last callback and before the end snapshot.
        require(all(0 <= t[k] <= cfg["blocks"]*n
                    for k in (side+"_frames", "peak_"+side+"_frames")),
                f"Invalid {side} fill level")
    require(reg["instructions"] > data["boot_instructions"] and
            reg["slots"] == reg["rx_words"] == reg["tx_words"]-1 and
            rendered == round(data["virtual_audio_s"]*48000), "Unexpected ARM, DMA or SAI progress")
    require(not any(reg[key] for key in ("overruns","underruns","rx_errors","tx_errors")),
            "Peripheral fault")
    points = data["markers"]
    stride = math.ceil(12000/n)
    require(data["impulses"] == len(range(0, calls-2*stride, stride)) ==
            len(points)+data["missing"], "Marker count mismatch")
    require(all(.98 < row["correlation"] <= 1.0000001 and math.isfinite(row["lag_ms"])
                for row in points), "Unusable marker")
    times = sorted(row["lag_ms"] for row in points if row["input_s"] >= 1)
    stats = data["latency_ms"]
    require(times and stats["samples"] == len(times) and stats["max"] == times[-1],
            "Missing or inconsistent steady probes")
    for p in (50, 95, 99):
        require(stats[f"p{p}"] == times[(len(times)*p+99)//100-1], "Inconsistent latency quantile")
    losses = t["input_overruns"] + t["output_underruns"] + data["missing"]
    return dict(label=cfg["label"], integrity=True, input_drops=t["input_overruns"],
                gaps=t["output_underruns"], missing=data["missing"], max_ms=times[-1],
                limit_ms=limit_ms, met_goal=losses == 0 and times[-1] < limit_ms)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", type=Path, nargs="+")
    parser.add_argument("--limit-ms", type=float, default=50)
    parser.add_argument("--require-goal", action="store_true")
    args = parser.parse_args()
    passed = True
    for path in args.paths:
        summary = audit(json.loads(path.read_bytes()), args.limit_ms)
        print(json.dumps(summary))
        passed &= summary["met_goal"]
    if args.require_goal and not passed:
        raise SystemExit(1)
