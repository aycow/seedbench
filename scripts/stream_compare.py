"""Counterbalance plain and fully observed runs with identical PCM, CPU and DMA checks."""
import hashlib
import json
import os
from statistics import median

from run import ROOT, RENODE, OUT, artifact, wav
from hardware.board import Board
from hardware.session import Session
from stream_bench import capacity, check, clock, health


def trial(profile, tiered):
    elf = artifact("passthrough")
    data = wav.PAIR.pack(8192, -4096)*1024
    silence = bytes(96*4)
    digest = hashlib.sha256()
    start = clock()
    with Session(ROOT, RENODE, elf, profile=profile) as s:
        launch = clock()-start
        board = Board(s, dict(version=1, controls=[]))
        before = clock()
        board.advance(200_000_000)
        s.align()
        boot = clock()-before
        costs = []
        for second in range(5):
            before = clock()
            output = b"".join(board.exchange(data) for _ in range(47))
            costs.append(clock()-before)
            source = data*47
            check(output == (silence+source[:-len(silence)] if not second else source),
                  "Warm stream differs")
            digest.update(output)
        warm = health(board)
        steady = capacity(board, 1024, 10, "passthrough")
        before = clock()
    end = clock()
    if profile:
        with (OUT/"session.trace").open(encoding="utf-8-sig") as f:
            label, count, total, stamp = f.readline().split()
            check(label == "cpu" and int(count) == int(total) == steady["registers"]["instructions"],
                  "Observer count differs")
    return dict(profile=profile, tiering=tiered, startup_s=launch, boot_s=boot,
                seconds_per_warm_window=47*1024/48000, warm_host_s=costs,
                warm_pcm_sha256=digest.hexdigest(), warm_stats=warm, steady=steady,
                close_s=end-before, cold_job_s=end-start)


if __name__ == "__main__":
    os.environ.pop("DOTNET_TieredCompilation", None)
    results = []
    for tiered in ("default", "off"):
        for profile in (False, True, True, False):
            if tiered == "off":
                os.environ["DOTNET_TieredCompilation"] = "0"
            result = trial(profile, tiered)
            if results:
                for key in ("warm_pcm_sha256", "warm_stats"):
                    check(result[key] == results[0][key], key)
                check(result["steady"]["registers"] == results[0]["steady"]["registers"],
                      "Divergent steady state")
            results.append(result)
            print(tiered, profile, result["boot_s"], result["warm_host_s"], result["steady"]["host_s"],
                  flush=True)
            (OUT/"stream-comparison.json").write_text(json.dumps(results, indent=2)+"\n")
        plain, observed = [median(r["steady"]["host_s"] for r in results
                                  if r["tiering"] == tiered and r["profile"] == mode)
                           for mode in (False, True)]
        print(tiered, "steady profile overhead %", 100*(observed/plain-1))
