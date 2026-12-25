"""Run public libDaisy stereo configurations through real IRQ handlers."""
import argparse
import json
import math
import random

from build import CONFIGS, build, digest
from check_profiles import check
from profile_firmware import profile
from run import OUT, artifact, wav


def stimulus(rate):
    rng = random.Random(1213)
    pairs = [(0, 0)] * 128 + [(32767, 0), (0, -32768), (-1, 1)] + [(0, 0)] * 125
    pairs.extend((rng.randrange(-32768, 32768), rng.randrange(-32768, 32768)) for _ in range(256))
    for i in range(512):
        phase = math.tau * (80 * i + (rate // 3 - 80) * i**2 / 1024) / rate
        pairs.append((round(20000 * math.sin(phase)), round(-9000 * math.cos(phase / 2))))
    return pairs


def audit(name):
    rate, block = CONFIGS[name]
    elf = artifact(name)
    path = OUT / "matrix.wav"
    pairs = stimulus(rate)
    wav.write(path, pairs, rate)
    r = profile(elf, elf.with_suffix(".map"), 225, track_memory=False,
                source=path, reference=path, latency=2*block)
    (OUT / f"{name}.profile.json").write_text(json.dumps(r, indent=2))
    check(elf.read_bytes() == (OUT / "observed.elf").read_bytes(), "Staged ELF differs")
    check(digest(elf) == r["memory"]["elf"]["sha256"], "ELF hash")
    audio, cpu = r["audio"], r["cpu"]
    dev = r["devices"]
    sai, dma, mux = dev["sai"], dev["dma"], dev["dmamux"]
    check(not audio["issues"], str(audio["issues"]))
    check(not cpu["counter_delta"] and not r["memory"]["invalid_accesses"], "CPU diagnostics")
    check(wav.read(OUT / "profile-capture.wav", rate) == [(0, 0)]*(2*block) + pairs,
          "Incorrect PCM or latency")
    check((audio["nominal_hz"], audio["frames_per_block"]) == (rate, block), "Configuration")
    expected_slots = round(2 * 16_000_000 * 295 / (6 * 16 * (4 if rate == 48000 else 2) * 256))
    check(sai["slot_hz"] == expected_slots, "PLL or divider")
    check(dev["clock"]["core_hz"] == 400_000_000, "Core clock")
    check((mux["c0cr"], mux["c1cr"]) == (87, 88), "DMAMUX")
    length = 4 * block
    visits = {f["name"]: f["entry_visits"] for f in cpu["functions"]}
    for i, direction in enumerate(("Tx", "Rx")):
        key = direction.lower()
        words = sai["slots"] + (1-i)
        check(dma[key+"_words"] == words and dma[key+"_length"] == length, "NDTR geometry")
        check(dma[key+"_wraps"] == words // length, "Circular reload")
        check(dma[f"s{i}_ndtr"] == length - words % length, "NDTR residual")
        check(dma[f"s{i}_par"] == 0x40015820 + 32*i, "DR address")
        check(0x30000000 <= dma[f"s{i}_m0ar"] <= 0x30048000-4*length, "D2 address")
        half = visits["HAL_SAI_"+direction+"HalfCpltCallback"]
        full = visits["HAL_SAI_"+direction+"CpltCallback"]
        check(0 <= half-full <= 1 and 0 <= words//(2*block)-half-full <= 1, "Half/full")
        check(0 <= visits[f"DMA1_Stream{i}_IRQHandler"]-half-full <= 1, "IRQ counts")
    check(0 <= half+full-audio["started"] <= 1 and full >= 10, "Callback deficit")
    check(all(c["frames"] == block and c["instructions"] in (None, 10+8*block)
              for c in cpu["callbacks"]), "Disassembly cost or ABI")
    print(name, sai["slots"], "slots", audio["completed"], "blocks, exact PCM", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--built", action="store_true", help="use prebuilt matrix ELFs")
    parser.add_argument("targets", nargs="*")
    args = parser.parse_args()
    OUT.mkdir(exist_ok=True)
    failures = []
    for name in args.targets or CONFIGS:
        if name not in CONFIGS:
            parser.error("Choose one of " + ", ".join(CONFIGS))
        if not args.built:
            build(name)
        try:
            audit(name)
        except (AssertionError, ValueError, RuntimeError) as error:
            print(name, "FAIL", error, flush=True)
            failures.append(name)
    check(not failures, str(failures))


if __name__ == "__main__":
    main()
