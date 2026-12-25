"""Bounded Renode runs. All observations are passive."""
import argparse
from collections import Counter
import json
from pathlib import Path
import re
import subprocess
import sys

from build import ROOT, RENODE, digest, output, paths

if not hasattr(sys,"daisy_runtime"):
    sys.path.insert(0, str(ROOT))
from audio import wavcheck as wav
from hardware.session import temporary_env, private_config, monitor_temp

OUT = ROOT / "out"
SYMBOLS = {
    "reset": "Reset_Handler",
    "main": "main",
    "configure": "_ZN5daisy9DaisySeed14ConfigureAudioEv",
    "start": "_ZN5daisy9DaisySeed10StartAudioEPFvPKPKfPPfjE",
    "tx": "DMA1_Stream0_IRQHandler",
    "rx": "DMA1_Stream1_IRQHandler",
    "half": "HAL_SAI_RxHalfCpltCallback",
    "full": "HAL_SAI_RxCpltCallback",
    "process": "_Z7ProcessPKPKfPPfj",
}


def artifact(variant):
    elf = paths(variant)[1].with_suffix(".elf")
    meta = json.loads(elf.with_suffix(".json").read_text())
    if hasattr(sys,"daisy_runtime"):
        if digest(elf)!=meta["sha256"]:
            raise ValueError("Installed example fingerprint changed. Repair the installation.")
        return elf
    for suffix, field in ((".elf", "sha256"), (".bin", "bin_sha256"), (".map", "map_sha256")):
        if digest(elf.with_suffix(suffix)) != meta[field]:
            raise ValueError(f"{suffix} differs from build manifest")
    return elf


def boot(variant="passthrough"):
    elf = artifact(variant)
    symbols = {fields[2]: fields[0] for line in output("arm-none-eabi-nm", elf).splitlines()
               if len(fields := line.split()) == 3}
    commands = [f"$elf=@{elf.relative_to(ROOT).as_posix()}", "include @platforms/reset.resc"]
    for label, name in SYMBOLS.items():
        observer = f"self.InfoLog('TRACE {label}')"
        commands.append(f'cpu AddHook 0x{symbols[name]} "{observer}"')
    return commands


def diagnostic(trace):
    first = next((line for line in trace.splitlines() if "POLL PC=" in line), None)
    return (first or "No sustained MMIO poll recorded") + "\n" + trace[-900:]


def execute(name, commands, timeout=60, *, unpaced=True):
    OUT.mkdir(exist_ok=True)
    script = OUT / (name + ".resc")
    log = OUT / (name + ".log")
    # Offline mode can advance faster than wall time without changing virtual time.
    pacing = ["emulation SetAdvanceImmediately true"] if unpaced else []
    script.write_text("\n".join([*pacing, *commands, 'echo "FINISHED"', "quit", ""]))
    with log.open("wb") as stream, monitor_temp(log.parent) as tmp:
        try:
            # Keep the writer open until exit. ConsoleIOSource otherwise queues EOF in a loop.
            with subprocess.Popen([RENODE, *private_config(tmp), "--disable-xwt", "--plain", "--console",
                                   "-e", f"include @out/{script.relative_to(OUT).as_posix()}"], cwd=ROOT, env=temporary_env(tmp),
                                  stdin=subprocess.PIPE, stdout=stream, stderr=subprocess.STDOUT) as result:
                try:
                    result.wait(timeout=timeout)
                except BaseException:
                    result.kill()
                    raise
        except subprocess.TimeoutExpired as error:
            tail = diagnostic(log.read_text(errors="replace"))
            raise TimeoutError(f"Wall watchdog ({timeout}s), see {log}\n{tail}") from error
    trace = log.read_text(errors="replace")
    if result.returncode or "FINISHED" not in trace or "[ERROR]" in trace:
        raise RuntimeError(f"See {log}\n{diagnostic(trace)}")
    return trace


def verify_boot(trace):
    events = re.findall(r"TRACE (\w+)", trace)
    if events[:4] != list(SYMBOLS)[:4] or "process" not in events:
        raise ValueError(f"Boot timeout, observed {events[:4]}\n{diagnostic(trace)}")
    if not re.search(r"True\s+0xF0\s+True\s+0x00000008", trace, re.I):
        raise ValueError(f"FMC, QSPI or board straps failed\n{trace[-400:]}")
    # Check the firmware actually configured PE2..6 AF6, PB11 low and quad mapped reads.
    pins, alternate, modes, outputs, ccr = [
        int(x, 16) for x in re.findall(r"(?m)^0x[0-9a-fA-F]+", trace)[-5:]]
    if (pins & 0x3ff0, alternate & 0xfffff00, modes & 0xc00000, outputs & 0x800,
            ccr & 0xfffffff) != (0x2aa0, 0x6666600, 0x400000, 0, 0xf18edeb):
        raise ValueError(f"Unexpected Seed2 configuration\n{trace[-400:]}")
    return Counter(events)


STATE = ["cpu PC", "fmc Ready", "qspi.nor ReadParameters", "qspi.nor QuadEnabled",
         "sysbus ReadDoubleWord 0x58020c10", "gpioE ReadDoubleWord 0",
         "gpioE ReadDoubleWord 32", "gpioB ReadDoubleWord 0", "gpioB ReadDoubleWord 20",
         "qspi ReadDoubleWord 20"]


LATENCY = 96
STATS = ["sai Slots", "sai SlotRate", "sai Underruns", "sai Overruns",
         "dma1 Wraps 0", "dma1 Wraps 1", "dma1 Transfers 0", "dma1 Transfers 1",
         "dmamux ReadDoubleWord 0", "dmamux ReadDoubleWord 4"]


def verify_audio(trace):
    counts = verify_boot(trace)
    stats = [int(x, 16) for x in re.findall(r"(?m)^0x[0-9a-fA-F]+", trace)]
    slots, rate, under, over, tx, rx, sent, received, req_a, req_b = stats[:10]
    if (rate, under, over, sent, received, req_a, req_b) != (96029, 0, 0, slots + 1, slots, 87, 88):
        raise ValueError(f"Clock, FIFO, request or transfer discrepancy: {stats}")
    if min(tx, rx, counts["half"], counts["full"]) < 10 or (tx, rx) != (sent // 192, received // 192):
        raise ValueError(f"Insufficient DMA wraps: {stats}, {counts}")
    # Allow an interrupt in progress at the end of the virtual time slice.
    events = re.findall(r"TRACE (rx|half|full|process)\b", trace)
    cycle = ["rx", "half", "process", "rx", "full", "process"]
    if any(event != cycle[i % len(cycle)] for i, event in enumerate(events)):
        raise ValueError("Unexpected RX interrupt/callback order")
    for beats, label in [(sent, "tx"), (received, "rx"), (received, "process")]:
        if not 0 <= beats // 96 - counts[label] <= 1:
            raise ValueError(f"Missing {label}: {stats}, {counts}")
    print(f"{slots} slots, {tx}/{rx} DMA wraps, {counts['process']} callbacks, no FIFO errors")


def render(source, capture, variant="passthrough", name="render", extra=LATENCY):
    if source.resolve() == capture.resolve() or (capture.exists() and capture.samefile(source)):
        raise ValueError("Choose a different output path")
    data = wav.read_pcm(source)
    frames = len(data) // wav.PAIR.size
    if frames > 10 * wav.RATE:
        raise ValueError("Maximum supported fixture is 10 seconds")
    OUT.mkdir(exist_ok=True)
    adc = OUT / (name + "-adc.raw")
    dac = OUT / (name + "-dac.raw")
    adc.write_bytes(data)
    # Renode resolves @paths relative to the invocation directory for existing files.
    dac.write_bytes(b"")
    count = frames + extra
    seconds = 0.20 + count / wav.RATE
    commands = boot(variant) + [f"sai.codec Open @out/{adc.name} {count}",
                                f'emulation RunFor "{seconds:.7f}"',
                                f"sai.codec Save @out/{dac.name}"] + STATS + STATE
    trace = execute(name, commands, timeout=60 + int(30 * seconds))
    verify_audio(trace)
    data = dac.read_bytes()
    if len(data) != count * wav.PAIR.size:
        raise ValueError(f"Expected {count} frames, captured {len(data) // 4}")
    wav.write_pcm(capture, data)
    print(f"Captured {count} frames in {capture}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", nargs="?", type=Path)
    parser.add_argument("capture", nargs="?", type=Path)
    parser.add_argument("--variant", choices=["passthrough", "half"], default="passthrough")
    args = parser.parse_args()
    if args.input and args.capture:
        render(args.input, args.capture, args.variant)
    elif args.input:
        parser.error("Supply both input and capture")
    else:
        verify_audio(execute("boot", boot(args.variant) + ['emulation RunFor "0.20"'] + STATS + STATE))
