"""Measure uninterrupted audio in a single machine, including warm and cold costs."""
import argparse
from datetime import datetime
import hashlib
import json
import re
import time

from build import ROOT, digest
from run import OUT, STATE, STATS, artifact, boot, execute, verify_audio, wav
from profiling import cpu, memory, monitors, performance
from check_profiles import check
from profile_firmware import parse_trace


def mark(label):
    return f'cpu HostMark sai "{label}"'


def timing(log, started, wall, windows):
    stamps = {}
    for m in re.finditer(r"MARK (\w+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+)", log):
        # Retain the raw GC reading in the monitor log only. The process-wide
        # value regressed between samples in some portable-runtime launches.
        tick, freq, unix_us, _, instructions, slots, first_slot = map(int, m.groups()[1:])
        stamps[m[1]] = dict(t=tick/freq, epoch=unix_us/1e6,
                            instructions=instructions, slots=slots)

    def between(a, b, field="t"):
        return stamps[b][field] - stamps[a][field]

    # Estimate time up to first command dispatch using Renode's local timestamp.
    fmt = "%H:%M:%S.%f"
    match = re.search(r"\[([\d:.]+)\] \[INFO\] Including script", log)
    parsed = datetime.strptime(match[1], fmt)
    first = (parsed.hour*3600 + parsed.minute*60 + parsed.second + parsed.microsecond/1e6)
    now = datetime.fromtimestamp(started)
    startup = (first - (now.hour*3600 + now.minute*60 + now.second + now.microsecond/1e6)) % 86400
    platform = stamps["ready"]["epoch"]-started-startup
    setup = between("ready", "setup")
    io = between("setup", "opened") + between("done", "saved")
    boot_time = between("opened", "warm")
    export = between("saved", "exported")
    query = between("exported", "end")
    result = dict(startup_s=startup, platform_s=platform, observer_setup_s=setup, codec_io_s=io,
                  boot_to_first_slot_s=first_slot/freq-stamps["opened"]["t"],
                  boot_and_warmup_s=boot_time, export_s=export, monitor_queries_s=query,
                  subprocess_s=wall, stopwatch_hz=freq, windows=[])
    for n in windows:
        label = f"w{n}"
        elapsed = between("warm", label)
        slots = between("warm", label, "slots")
        period_ns = (10**9 + 96029 - 1) // 96029
        check(abs(slots - n*1e9/period_ns) <= 1, f"Unexpected virtual pacing at {n} s: {slots}")
        result["windows"].append(dict(virtual_s=n, host_s=elapsed, audio_s_per_host_s=n/elapsed,
                                      slots=slots, instructions=between("warm", label, "instructions")))
    result["remaining_host_s"] = wall - (startup + platform + setup + io + boot_time + export
                                          + query + between("warm", "done"))
    return result


def run(mode, windows, reference, paced=False):
    elf = artifact("passthrough")
    base = "reference" if reference else ("paced" if paced else "optimized")
    name = f"sustain-{base}-{mode}"
    seconds = windows[-1]
    source = OUT / "sustain.wav"
    capture = OUT / "sustain-capture.wav"
    adc, dac = OUT / "sustain-adc.raw", OUT / "sustain-dac.raw"
    trace = OUT / "sustain.trace"
    # Input generation is outside the measured file handling interval.
    wav.generate(source, seconds * 48000)
    start = time.perf_counter()
    if reference:
        samples = wav.read(source)
        adc.write_bytes(b"".join(wav.PAIR.pack(*pair) for pair in samples))
    else:
        adc.write_bytes(wav.read_pcm(source))
    dac.write_bytes(b"")
    input_time = time.perf_counter() - start
    commands = [f"$elf=@{elf.relative_to(ROOT).as_posix()}", "include @platforms/reset.resc",
                "include @scripts/Benchmark.cs", mark("ready")]
    if reference:
        commands.append("dma1 BulkCopy true")
    if mode == "profile":
        layout = memory.analyze(elf, elf.with_suffix(".map"))
        functions = cpu.functions(layout)
        callback = cpu.callback_address(functions, "Process")
        (OUT / "bench-functions.trace").write_text("".join(f"{a}\n" for a in functions))
        trace.write_bytes(b"")
        commands += ["include @profiling/Observer.cs",
                     f"cpu BeginObservation true @out/bench-functions.trace {callback}",
                     "cpu WatchAudio sai dma1 dmamux"]
    elif mode == "logging":
        commands += boot()[2:]
    commands += [mark("setup"), f"sai.codec Open @out/sustain-adc.raw {seconds*48000+96}",
                 mark("opened"), 'emulation RunFor "0.200"']
    if mode == "detail":
        commands += ["sai Measure true", "dma1 Measure true"]
    if mode == "blocks":
        commands.append("cpu StartBlockTiming")
    commands.append(mark("warm"))
    previous = 0
    for n in windows:
        commands += [f'emulation RunFor "{n-previous}"', mark(f"w{n}")]
        previous = n
    commands += [mark("done"), "sai.codec Save @out/sustain-dac.raw", mark("saved")]
    if mode == "profile":
        commands.append("cpu SaveObservation @out/sustain.trace")
    commands.append(mark("exported"))
    if mode == "logging":
        commands += STATS + STATE
    commands += monitors.commands(monitors.MONITORS)
    if mode == "detail":
        commands += monitors.commands([DETAIL])
    if mode == "blocks":
        commands.append("cpu BlockTiming")
    commands += [mark("end")]
    started = time.time()
    start = time.perf_counter()
    log = execute(name, commands, timeout=120+seconds*40, unpaced=not (reference or paced))
    wall = time.perf_counter() - start
    result = timing(log, started, wall, windows)
    start = time.perf_counter()
    data = dac.read_bytes()
    if reference:
        wav.write(capture, wav.PAIR.iter_unpack(data))
    else:
        wav.write_pcm(capture, data)
    result.update(host_wav_io_s=input_time+time.perf_counter()-start,
                  log_bytes=(OUT / (name+".log")).stat().st_size,
                  variant=base, mode=mode, elf_sha256=digest(elf), pcm_sha256=digest(dac))
    check(data == bytes(96*4) + adc.read_bytes(), "Nonzero prefix, PCM or length mismatch")
    check(wav.read_pcm(capture) == bytes(96*4) + wav.read_pcm(source), "WAV mismatch")
    devices = monitors.snapshots(log, monitors.MONITORS)
    result["devices"] = devices
    idle = dict(callback_address=None, callbacks=[])
    check(not performance.analyze(idle, devices)["issues"], "Transport fault")
    if mode == "logging":
        verify_audio(log.partition("snapshot-clock")[0])
    if mode == "blocks":
        ticks, count, instructions = map(int, re.search(r"BLOCKS (\d+) (\d+) (\d+)", log).groups())
        check(instructions == result["windows"][-1]["instructions"], "Incomplete block measurement")
        result.update(block_wall_s=ticks/result["stopwatch_hz"], translated_blocks=count)
    if mode == "detail":
        values = monitors.snapshots(log, [DETAIL])["cost"]
        result["peripheral"] = {k: v/result["stopwatch_hz"] if k.endswith("_s") else v
                                for k, v in values.items()}
    if mode == "profile":
        start = time.perf_counter()
        rows = parse_trace(trace)
        report = cpu.analyze(elf, functions, rows, callback)
        memory.runtime(layout, rows, log, True)
        activity = monitors.activity(rows, report["virtual_ns"])
        audio = performance.analyze(report, devices)
        check(not report["counter_delta"] and not audio["issues"] and not layout["invalid_accesses"],
              f"Profile diagnostics {audio['issues']}")
        check(audio["completed"] >= 1000*seconds and audio["callback_instructions"] ==
              dict(min=394, mean=394, max=394), "Unexpected callback costs")
        result.update(audio=audio, interrupts=activity["interrupts"], trace_bytes=trace.stat().st_size,
                      timeline_sha256=hashlib.sha256(json.dumps(rows["timeline"]).encode()).hexdigest(),
                      analysis_s=time.perf_counter()-start)
    result["end_to_end_s"] = wall + result["host_wav_io_s"] + result.get("analysis_s", 0)
    print(name, result["windows"], flush=True)
    path = OUT / (name+".json")
    path.write_text(json.dumps(result, indent=2)+"\n")
    return result


DETAIL = monitors.Monitor("cost", {"slot_inclusive_s": "sai HostTicks", "dma_s": "dma1 HostTicks",
                                    "slot_inclusive_bytes": "sai HostBytes", "dma_bytes": "dma1 HostBytes"})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    options = parser.add_mutually_exclusive_group()
    options.add_argument("--reference", action="store_true", help="original DMA and PCM paths, paced")
    options.add_argument("--paced", action="store_true", help="retain default Renode wall-clock pacing")
    parser.add_argument("--modes", nargs="+", choices=("plain", "profile", "detail", "logging", "blocks"),
                        default=["plain", "profile", "detail", "logging", "blocks"])
    args = parser.parse_args()
    OUT.mkdir(exist_ok=True)
    for mode in args.modes:
        run(mode, [1, 5, 10] if mode in ("plain", "profile") else [1], args.reference, args.paced)
