"""Run matched performance trials and reject changes in guest observations."""
import argparse
import json
from statistics import median

from sustain import OUT, run
from check_profiles import check


def signature(r):
    return {key: r.get(key) for key in ("elf_sha256", "pcm_sha256", "devices", "audio",
                                        "interrupts", "timeline_sha256")} | {
        "work": [(w["instructions"], w["slots"]) for w in r["windows"]]}


def summarize(trials):
    result = []
    for mode, variant in sorted({(r["mode"], r["variant"]) for r in trials}):
        matched = [r for r in trials if (r["mode"], r["variant"]) == (mode, variant)]
        phases = {key: median(r[key] for r in matched) for key in matched[0] if key.endswith("_s")}
        windows = []
        for j, w in enumerate(matched[0]["windows"]):
            values = [r["windows"][j]["host_s"] for r in matched]
            windows.append(dict(virtual_s=w["virtual_s"], median_host_s=median(values),
                                min_host_s=min(values), max_host_s=max(values),
                                audio_s_per_host_s=w["virtual_s"]/median(values)))
        result.append(dict(mode=mode, variant=variant, trials=len(matched), windows=windows,
                           median_seconds=phases))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--include-paced", action="store_true",
                        help="add a control with optimized transfers and ordinary wall-clock pacing")
    args = parser.parse_args()
    OUT.mkdir(exist_ok=True)
    trials = []
    for mode in ("plain", "profile"):
        expected = None
        for i in range(3):
            for reference in ((True, False) if i % 2 == 0 else (False, True)):
                r = run(mode, [1, 5, 10], reference)
                expected = expected or signature(r)
                check(signature(r) == expected, "Execution or timeline diverged")
                trials.append(r)
                (OUT / "sustained.json").write_text(json.dumps(trials, indent=2)+"\n")
        versions = ["reference", "optimized"]
        if args.include_paced:
            versions.append("paced")
            for _ in range(3):
                r = run(mode, [1, 5, 10], False, paced=True)
                check(signature(r) == expected, "Paced execution diverged")
                trials.append(r)
                (OUT / "sustained.json").write_text(json.dumps(trials, indent=2)+"\n")
        for version in versions:
            matches = [r for r in trials if r["mode"] == mode and r["variant"] == version]
            print(mode, version, "median seconds",
                  [median(r["windows"][j]["host_s"] for r in matches) for j in range(3)],
                  "cold", median(r["end_to_end_s"] for r in matches), flush=True)
    (OUT / "performance-summary.json").write_text(json.dumps(summarize(trials), indent=2)+"\n")


if __name__ == "__main__":
    main()
