"""Optional headless profiling for Daisy firmware ELFs."""
import argparse
import json
import math
from pathlib import Path
from check_elf import handoff
import shutil
import time

from run import OUT, artifact, execute, wav
from profiling.trace import parse_trace
from profiling import cpu, memory, monitors, performance


def observe(elf, milliseconds, track_memory, functions, callback, folded_from, source, latency, with_adc=False, workspace=OUT, board="seed2-dfm"):
    reset = {"seed3": "seed3", "seed2-dfm": "reset"}[board]
    workspace.mkdir(exist_ok=True)
    image = workspace / "observed.elf"
    if elf.resolve() != image.resolve():
        shutil.copyfile(elf, image)
    trace = workspace / "observed.trace"
    trace.write_bytes(b"")
    (workspace / "functions.trace").write_text("".join(f"{address}\n" for address in functions))
    commands = ["$elf=@out/observed.elf", f"include @platforms/{reset}.resc", *handoff(image.read_bytes()),
                "include @profiling/Observer.cs",
                f"cpu BeginObservation {str(track_memory).lower()} @out/functions.trace {callback}",
                "cpu WatchAudio sai dma1 dmamux"]
    if with_adc:
        commands[2:2] = ["include @peripherals/H750Adc.cs",
                         "machine LoadPlatformDescription @platforms/controls.repl"]
    if source:
        rate = wav.profile_rate(source)
        data = wav.read_pcm(source, rate)
        count = len(data) // wav.PAIR.size + latency
        if count > milliseconds * rate // 1000:
            raise ValueError("Increase --milliseconds to cover the fixture, startup and latency")
        (workspace / "profile-adc.raw").write_bytes(data)
        (workspace / "profile-dac.raw").write_bytes(b"")
        commands.append(f"sai.codec Open @out/profile-adc.raw {count}")
    if folded_from is not None:
        if not 0 < folded_from < milliseconds:
            raise ValueError("Choose a folded-stack start inside the run")
        (workspace / "renode.folded").write_bytes(b"")
        commands += [f'emulation RunFor "{folded_from / 1000:.3f}"',
                     "cpu EnableProfilerCollapsedStack @out/renode.folded false 16777216",
                     f'emulation RunFor "{(milliseconds - folded_from) / 1000:.3f}"',
                     "cpu DisableProfiler"]
    else:
        commands.append(f'emulation RunFor "{milliseconds / 1000:.3f}"')
    commands.append("cpu SaveObservation @out/observed.trace")
    commands += monitors.commands(monitors.MONITORS)
    if source:
        commands.append("sai.codec Save @out/profile-dac.raw")
    start = time.perf_counter()
    folder = workspace.relative_to(OUT).as_posix()
    if workspace != OUT:
        commands = [cmd.replace("@out/", f"@out/{folder}/") for cmd in commands]
    log = execute("observed" if workspace == OUT else folder+"/observed", commands, timeout=120)
    wall = time.perf_counter() - start
    if source:
        raw = (workspace / "profile-dac.raw").read_bytes()
        if len(raw) != count * wav.PAIR.size:
            raise ValueError(f"Only captured {len(raw)//4}/{count} frames. Increase --milliseconds")
        wav.write_pcm(workspace / "profile-capture.wav", raw, rate)
    return parse_trace(trace), log, wall


def profile(elf, map_path, milliseconds, track_memory=True, callback_name="Process", folded_from=None,
            *, cpi=None, source=None, reference=None, latency=96, with_adc=False, workspace=OUT, board="seed2-dfm"):
    report = dict(schema=1, memory=memory.analyze(elf, map_path))
    if milliseconds:
        functions = cpu.functions(report["memory"])
        callback = cpu.callback_address(functions, callback_name)
        rows, log, wall = observe(elf, milliseconds, track_memory, functions, callback, folded_from,
                                  source, latency, with_adc, workspace, board)
        memory.runtime(report["memory"], rows, log, track_memory)
        report["cpu"] = cpu.analyze(elf, functions, rows, callback)
        if callback_name is None:
            report["cpu"]["callback_selection"] = "unique signature candidate" if callback else "unavailable or ambiguous"
        report["devices"] = monitors.snapshots(log, monitors.MONITORS)
        report["activity"] = monitors.activity(rows, report["cpu"]["virtual_ns"])
        audio = performance.analyze(report["cpu"], report["devices"], cpi)
        report["audio"] = audio
        if source and wav.sample_rate(source) != audio["nominal_hz"]:
            raise ValueError("WAV sample rate disagrees with the observed SAI configuration")
        if reference:
            audio["comparison"] = performance.verify_samples(reference, workspace / "profile-capture.wav", latency)
            if not audio["comparison"]["passed"]:
                audio["issues"].append("capture/reference discontinuity or sample mismatch")
        if folded_from is not None:
            report["cpu"]["folded_stack"] = dict(start_ms=folded_from, path=(workspace / "renode.folded").relative_to(OUT.parent).as_posix())
        report["host_wall_seconds"] = wall
        report["requested_virtual_ms"] = milliseconds
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", nargs="?", default="passthrough", help="built variant or ELF path")
    parser.add_argument("--map", type=Path)
    parser.add_argument("--json", type=Path, default=OUT / "report.profile.json")
    parser.add_argument("--static", action="store_true")
    parser.add_argument("--no-memory-trace", action="store_true")
    parser.add_argument("--milliseconds", type=int, default=200)
    parser.add_argument("--callback", default="Process", help="ELF name or 0x address")
    parser.add_argument("--folded-from-ms", type=int, help="start Renode's optional folded stack export")
    parser.add_argument("--cpi", type=float, help="explicit assumed cycles per instruction")
    parser.add_argument("--input", type=Path, help="PCM16 stimulus, capture in out/profile-capture.wav")
    parser.add_argument("--reference", type=Path, help="expected output before latency")
    parser.add_argument("--latency", type=int, default=96, help="extra capture frames")
    args = parser.parse_args()
    if not 1 <= args.milliseconds <= 2000:
        parser.error("Virtual time must be 1..2000 ms")
    if args.cpi is not None and (args.cpi <= 0 or not math.isfinite(args.cpi)):
        parser.error("CPI must be positive and finite")
    if args.latency < 0 or (args.reference and not args.input):
        parser.error("Latency must be nonnegative and reference requires input")
    if args.static and (args.input or args.folded_from_ms is not None or args.cpi):
        parser.error("Runtime options require a dynamic profile")
    elf = Path(args.target) if args.target.lower().endswith(".elf") else artifact(args.target)
    sibling = elf.with_suffix(".map")
    inputs = [elf, args.map or sibling, args.input, args.reference]
    if args.json.suffix.lower() != ".json" or any(
            path and path.resolve() == args.json.resolve() for path in inputs):
        parser.error("Choose a separate .json output file")
    if any(path and path.resolve() == (OUT / "profile-capture.wav").resolve()
           for path in (args.input, args.reference)):
        parser.error("Choose a stimulus/reference outside the capture path")
    report = profile(elf, args.map or (sibling if sibling.exists() else None),
                     0 if args.static else args.milliseconds, not args.no_memory_trace,
                     args.callback, args.folded_from_ms, cpi=args.cpi, source=args.input,
                     reference=args.reference, latency=args.latency)
    args.json.parent.mkdir(parents=True, exist_ok=True)
    args.json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    memory.summary(report["memory"])
    if "cpu" in report:
        cpu.summary(report["cpu"])
        performance.summary(report["audio"])
        monitors.summary(report["devices"], report["activity"])
        print(f"Virtual {report['cpu']['virtual_ns']/1e6:.3f} ms, host {report['host_wall_seconds']:.2f} s")
    print("Report", args.json)


if __name__ == "__main__":
    main()
