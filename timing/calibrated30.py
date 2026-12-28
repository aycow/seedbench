"""Opt-in M31 session. Inputs and outputs are private to one analysis job."""
import hashlib
import json
import math
from pathlib import Path
import struct
import sys
import subprocess
import time
from collections import defaultdict
from sampling30 import DEFAULTS, SEED, classify, plan, reconstruct


def unsupported(message):
    return dict(schema=1, available=False, evidence_limitations=[str(message)[:600]])


def requested(req):
    p = req.get("preset", "quick").lower()
    n, limit = DEFAULTS[p]
    config = dict(req)
    for key, default, minimum, maximum in [
        ("observe", n, 1, 30000), ("samples", limit, 1, 64),
        ("seed", SEED, 0, 2**32-1), ("duration_ms", None, 1, 60000)
    ]:
        x = req.get(key, default)
        if x is None and default is None:
            continue
        if type(x) is not int or not minimum <= x <= maximum:
            raise ValueError("Invalid sampling option " + key)
        config[key] = x
    if (req.get("board", "seed3") != "seed3" or req.get("hardware_profile", "seed3") != "seed3"
            or req.get("scope", "callback") not in ("callback", "service")
            or type(req.get("startup", False)) is not bool):
        raise ValueError("Unsupported hardware, analysis scope or startup option. Use the Seed3 internal profile.")
    return config


def replay(exe, elf, traces):
    requests = [json.dumps(dict(elf=str(elf), trace=str(p),
                variants=[dict(v=31, tag="v", timeline=256)])) for p in traces.values()]
    if not 1 <= len(requests) <= 64:
        raise ValueError("No matching representative traces.")
    result = subprocess.run([str(exe)], input=("\n".join(requests)+"\n").encode(),
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120,
                            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    if result.returncode or len(result.stdout) > 16*1024*1024:
        raise ValueError("Timing process stopped or exceeded the response limit.")
    replies = {}
    for i, line in zip(traces, result.stdout.splitlines(), strict=True):
        x = json.loads(line)
        if x.get("error"):
            raise ValueError("Callback %d. %s" % (i, str(x["error"])[:300]))
        if (x.get("schema") != "seedbench.m31/v1" or not 0 < x["slots"] <= 600000
                or not 0 < x["v"]["cycles"] < 2**40 or len(x["v"]["steps"]) > 256):
            raise ValueError("Unrecognized or incomplete calibrated replay.")
        replies[i] = x
    return replies


def image_sizes(elf):
    with open(elf, "rb") as f:
        header = f.read(52)
        if header[:6] != b"\x7fELF\x01\x01":
            return {}
        offset = struct.unpack_from("<I", header, 28)[0]
        stride, n = struct.unpack_from("<HH", header, 42)
        result = dict(flash_bytes=0, ram_bytes=0)
        if not 32 <= stride <= 256 or n > 1024:
            return {}
        for i in range(n):
            f.seek(offset+i*stride)
            typ, _, vaddr, paddr, filesz, memsz = struct.unpack("<6I", f.read(24))
            if typ == 1 and 0x08000000 <= paddr < 0x08200000:
                result["flash_bytes"] += filesz
            if typ == 1 and (0x20000000 <= vaddr < 0x40000000 or vaddr < 65536):
                result["ram_bytes"] += memsz
        return result


def service_overhead(n):
    # M28 measured conversion slopes + dispatch and outer software intercepts.
    return 675.1341145833335 + 89.67034040178571*n


def instruction_mix(replies, selection, n):
    """Mean executed instructions per callback, weighted by represented mass."""
    buckets = defaultdict(float)
    for i, item in replies.items():
        weight = selection["weights"][i] / n
        for op, count in item.get("counts", {}).items():
            if type(count) is not int or count < 0 or count > item["slots"]:
                raise ValueError("Invalid observed instruction counts.")
            if ".f64" in op and not op.startswith("vcvt"):
                buckets["double"] += count * weight
            if op.startswith(("vdiv", "sdiv", "udiv")):
                buckets["divisions"] += count * weight
            if op.startswith("vcvt"):
                buckets["conversions"] += count * weight
            if op.startswith(("push", "pop", "vpush", "vpop")):
                buckets["stack"] += count * weight
            if op.startswith(("vldm", "vstm")):
                buckets["vector_transfers"] += count * weight
    return {key: round(count, 3) for key, count in sorted(buckets.items())}


def guidance(counts, steps):
    # Suggestions depend only on observed operations. No numerical equivalence is assumed.
    tips = []
    for field, action in (
        ("double", "double-precision operations. Check for unintended promotions or unsuffixed constants. Test numerical error on the rebuilt image."),
        ("divisions", "divisions. Check whether a divisor is invariant before moving work outside the loop. Verify rounding and zero handling."),
        ("conversions", "floating-point conversions. Inspect repeated changes of representation in inner loops."),
        ("stack", "stack transfers. Inspect register spills and call boundaries before changing inlining.")):
        value = counts.get(field, 0)
        if value >= 1:
            tips.append(f"About {value:.0f} {action} Counts are per block.")
    step = max(steps, key=lambda x: x.get("wait", 0), default={})
    if step.get("wait", 0) >= 3:
        tips.append(f"Inspect {step['pc']} in Execution. The displayed prefix has a modeled wait of {step['wait']} cycles here. Check dependencies before reordering.")
    return tips


def assemble(rows, selection, replies, *, identity, frames, rate, req, limitations=()):
    n = len(rows)
    period = 400000000 * frames / rate
    if any(r["slots"] != rows[i]["instructions"] for i, r in replies.items()):
        raise ValueError("Timing replay disagrees with the observation length.")
    service = req.get("scope") == "service"
    surcharge = service_overhead(frames) if service else 0
    costs = {i: r["v"]["cycles"] + surcharge for i, r in replies.items()}
    timeline, q = reconstruct(selection, costs)
    ids = selection["ids"]
    states, hotspots = defaultdict(list), defaultdict(lambda: [0., 0., ""])
    memory = dict(i_misses=0, d_misses=0, writebacks=0, cold=0, warm=0)
    notices = list(limitations)
    if n < 100:
        notices.append("Too few observations for extreme percentile inference. Use the timeline.")
    for i, sid in enumerate(ids):
        states[sid].append(i)
    summary = []
    for sid, members in sorted(states.items()):
        y = [timeline[i] for i in members]
        summary.append(dict(id=sid, count=len(y), first=min(members), last=max(members),
                            cycles=sum(y)/len(y), peak=max(y), samples=sum(i in costs for i in members),
                            instructions=round(sum(rows[i]["instructions"] for i in members)/len(y))))
    for i, rep in replies.items():
        m = selection["weights"][i] / n
        x = rep["v"]
        for field, v in zip(memory, [*x["miss"], x["history"][0], x["history"][-1]], strict=True):
            memory[field] += v*m
        for f in rep.get("hotspots", [])[:64]:
            k = (f["name"], f["pc"])
            a = hotspots[k]
            a[0] += f["cycles"]*m
            a[1] += f["instructions"]*m
    functions = [dict(name=name[:256], cycles=a[0], instructions=round(a[1]), pc=pc)
                 for (name, pc), a in sorted(hotspots.items(), key=lambda kv: -kv[1][0])[:64]]
    peak = max(costs, key=costs.get)
    hints = []
    if q["max"] > q["p50"]*1.25:
        hints.append("Inspect callback index %d. Spread periodic work across blocks and verify the new peak." % peak)
    if functions:
        hints.append("Start with %s. Compare an optimized build under identical input and controls." % functions[0]["name"][:120])
    if memory["cold"] > 1.1 * memory["warm"]:
        hints.append("Compare instruction placement and warm-up behavior before moving code to ITCM.")
    if memory["d_misses"] > 0:
        hints.append("Check cache-line locality and data placement of the working set.")
    counts = instruction_mix(replies, selection, n)
    hints.extend(guidance(counts, replies[peak]["v"]["steps"]))
    coarse = selection["distinct"] > len(states)
    io = any(r.get("unpriced", 0) or r.get("unknown_services", 0) for r in replies.values())
    if io:
        notices.append("Device service is approximate. No supported bound on peripheral latency.")
    if coarse:
        notices.append("Similar paths were grouped under the sample limit. Increase detailed samples.")
    if selection["nonstationary"]:
        notices.append("State frequencies shifted between halves. Observe a longer window.")
    if n < 1000:
        notices.append("Short observation. Rare paths or slow changes may be missing.")
    if n < req["observe"]:
        notices.append("Observed %d of %d requested callbacks." % (n, req["observe"]))
    if req.get("startup"):
        notices.append("Observation includes startup.")
    notices.extend(["Experimental estimate for internal memory at 400 MHz. No physical measurements.",
                    "Warm replay approximates history. Peak is the highest analyzed sample, not a worst-case bound.",
                    "Median band is an empirical sensitivity range, not a confidence guarantee."])
    if service:
        notices.append("Software span adds prior conversion and interrupt costs. Entry latency and return are excluded.")
    if counts.get("vector_transfers"):
        notices.append("Floating-point list transfers use an empirical schedule. Register dependencies and placement can change the cost.")
    ratio = .2 if not coarse and not selection["nonstationary"] else .35
    radius = max(350, ratio*q["p50"])
    return dict(schema=1, available=True, model_version="M31.1", hardware_profile="Seed3 internal",
                firmware_identity=identity, core_hz=400000000, sample_rate=rate, block_size=frames,
                execution_scope="service" if service else "callback", observed_callbacks=n,
                sampled_callbacks=len(costs), period=period, period_blocks=selection["period"],
                nonstationary=selection["nonstationary"], quantiles=q,
                prediction_intervals=[max(0, q["p50"]-radius), q["p50"]+radius],
                deadline_classification=classify(q["max"], period, sufficient=n >= 64 and not io,
                    drift=selection["nonstationary"] or (coarse and q["max"] > .6*period)),
                highest_observed_instructions=max(r["instructions"] for r in rows),
                percentile_support=[p for p in [50, 90, 95, 99] if n * (100-p) >= 500],
                estimated_std_cycles=math.sqrt(sum((v-q["mean"])**2 for v in timeline)/len(timeline)),
                sampling_coverage=sum(selection["weights"].values())/n,
                distinct_signatures=selection["distinct"], sampling_fraction=len(costs)/n,
                execution_states=summary, timeline=[[ids[i], r["instructions"], timeline[i], int(i in costs)]
                                                    for i, r in enumerate(rows)],
                signatures=[format(r["path"], "x") for r in rows],
                interrupts=sum(r.get("interrupts", 0) for r in rows),
                startup=req.get("startup", False), peak_index=peak,
                seed=selection["seed"], hotspots=functions, steps=replies[peak]["v"]["steps"],
                memory_statistics={k: round(v) for k,v in memory.items()},
                instruction_mix=counts, optimization_candidates=hints, unsupported_features=["External SDRAM timing", "Event-to-return latency"],
                evidence_limitations=notices)


def annotate(result, elf):
    """Optional local debug data. Never use symbols for estimates or selection."""
    if hasattr(sys, "daisy_runtime"):
        tool = Path(sys.daisy_runtime) / "debug/arm-none-eabi-addr2line.exe"
    else:
        base = Path(__file__).resolve().parents[1]
        tool = base / ".deps/gcc-arm-none-eabi-10-2020-q4-major/bin/arm-none-eabi-addr2line.exe"
    if not tool.is_file():
        return
    rows = [*result["steps"], *result["hotspots"]]
    pcs = sorted(set(x["pc"] for x in rows))
    if not 1 <= len(pcs) <= 320:
        return
    try:
        proc = subprocess.run([str(tool), "-C", "-f", "-s", "-e", str(elf), *pcs],
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=4,
                              creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    except (OSError, subprocess.TimeoutExpired):
        return
    lines = proc.stdout.decode("utf8", "replace").splitlines()
    if proc.returncode or len(lines) != 2*len(pcs):
        return
    names = dict(zip(pcs, zip(lines[::2], lines[1::2])))
    for row in rows:
        display, source = names[row["pc"]]
        if source and not source.startswith("??"):
            row["source"] = source.replace("\\", "/").rsplit("/", 1)[-1][:160]
        if display and display != "??":
            row["display"] = display[:256]


def process(elf, work, req, opts, desktop, notify, exe, report):
    from observe30 import profile
    req = requested(req)
    cfg = report["configuration"]
    frames = cfg.get("frames")
    rate = cfg.get("sample_hz")
    if not exe.is_file():
        return unsupported("Calibrated timing tool is missing. Repair the installation or rebuild the matching analyzer.")
    if not (report["coverage"]["constant_configuration"] and cfg["core_verified"]
            and cfg["core_hz"] == 400000000 and cfg["hclk_hz"] == 200000000 and cfg["stable_endpoints"]
            and rate and min(abs(rate/f-1) for f in (48000, 96000)) < .01
            and frames and 1 <= frames <= 256 and not cfg.get("handoff")):
        hint = ("For the bundled demos, select Original trace capture in Performance settings. "
                if hasattr(sys, "daisy_runtime") else "")
        return unsupported(hint + "Requires verified 400 MHz Seed3 clocks, fixed stereo DMA framing and 48 or 96 kHz. "
                           + "Observed core clock %s Hz." % cfg.get("core_hz", "unverified"))
    selection = {}
    def choose(rows):
        notify("states", "Identifying execution states and preserving rare paths.")
        selection.update(plan(rows, req["samples"], req["seed"]))
        return selection["selected"]
    start = time.monotonic()
    notify("observe", "Observing firmware callbacks and recording path signatures.")
    data = profile(elf, work, req, opts, desktop, choose, notify)
    if not selection or sum(selection["weights"].values()) != len(data["rows"]):
        raise ValueError("Observation stopped before representative selection.")
    if plan(data["rows"], req["samples"], req["seed"]) != selection:
        raise ValueError("Observation changed during selection.")
    notify("model", "Estimating hardware timing from the verified ARM paths.")
    before = time.monotonic()
    answers = replay(exe, elf, data["traces"])
    notify("reconstruct", "Generating the frequency-weighted report.")
    result = assemble(data["rows"], selection, answers, identity=report["firmware"],
                      frames=frames, rate=rate, req=req, limitations=data.get("limitations", []))
    annotate(result, elf)
    result.update(image_sizes(elf), calibrated_ms=round((time.monotonic()-start)*1000),
                  replay_ms=round((time.monotonic()-before)*1000),
                  analyzer_sha256=hashlib.sha256(exe.read_bytes()).hexdigest())
    return result
