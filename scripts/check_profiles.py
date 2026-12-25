"""Run independent cross-checks against the benchmark images in Renode."""
import json
from math import comb, trunc

from build import build
from profile_firmware import profile
from run import OUT, artifact, wav


def check(condition, explanation):
    if not condition:
        raise AssertionError(explanation)


def capture(name, **options):
    elf = artifact(name)
    report = profile(elf, elf.with_suffix(".map"), 200, **options)
    (OUT / f"{name}.profile.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    banks = report["memory"]["banks"]
    check(banks["FLASH"]["footprint"] == elf.with_suffix(".bin").stat().st_size, "Load image size")
    check(not report["memory"]["invalid_accesses"], "Unexpected invalid access")
    check(report["cpu"]["counter_delta"] == 0, "Translation count disagrees with CPU")
    audio = report["audio"]
    check(audio["nominal_hz"] == 48000 and audio["frames_per_block"] == 48, "Audio format")
    check(audio["nominal_cycles_per_block"] == 400_000, "Cycle budget")
    if name != "overload":
        check(not audio["issues"], str(audio["issues"]))
        check_irqs(report)
    print(name, audio["callback_instructions"], audio["issues"], flush=True)
    return report


def check_irqs(report):
    activity = report["activity"]
    devices, signals = report["devices"], activity["signals"]
    irqs = {item["name"]: item for item in activity["interrupts"]}
    visits = {item["name"]: item["entry_visits"] for item in report["cpu"]["functions"]}
    check(not activity["unmatched_exits"], "Unpaired IRQ return")
    for i, direction in enumerate(("tx", "rx")):
        name = f"DMA1_Stream{i}"
        irq = irqs[name]
        check(devices["dmamux"][f"c{i}cr"] & 127 == 87+i, "DMAMUX route")
        check(signals[f"sai.{direction}"]["assertions"] == signals[f"dmamux.ch{i}"]["assertions"]
              == devices["dma"][direction+"_words"], "Transfer count")
        check(irq["entries"] == visits[name+"_IRQHandler"] ==
              signals[f"dma1.stream{i}.irq"]["assertions"], "IPSR or IRQ edge count")
        check(abs(irq["active_hz"] - report["audio"]["configured_hz"]/48) < 2, "IRQ rate")
    check(irqs["SysTick"]["entries"] == visits["SysTick_Handler"], "SysTick vector")
    check(sum(e["event"] == "callback_enter" for e in activity["timeline"])
          == irqs["DMA1_Stream1"]["entries"], "RX callback count")


def check_memory(report):
    data = report["memory"]
    known = {item["name"]: item for item in data["symbols"]}
    for name, size, bank in (("initialValue", 4, "SRAM"), ("fixedState", 1024, "SRAM"),
                             ("externalState", 16384, "SDRAM")):
        check((known[name]["size"], known[name]["bank"]) == (size, bank), name)
    check(known["externalState"]["cpu_data_bytes"] == 48 * 4, "SDRAM access coverage")
    check(data["stack"]["observed_depth"] >= 512 * 4, "Stack scratch space")
    print("PASS allocation, observed SDRAM, stack and load image")


def impulse_coefficient(name, n):
    # Closed-form test oracles only. Neither feeds the emulated codec.
    if name == "biquad":
        # H(q) = (1 + 2q + q^2) / (4 + q^2), q is a unit delay.
        if n == 0:
            return 0.25
        return (0.5 if n % 2 else 0.1875) * (-0.25)**((n-1)//2)
    # Coefficient of q^n in ((q - 1/2) / (1 - q/2))^24.
    # Combine terms as exact integers to avoid numerical cancellation.
    numerator = sum(comb(24, k) * (-1)**(24-k) * comb(23+n-k, n-k) * 4**k
                    for k in range(min(n, 24)+1))
    return numerator / (1 << (n+24))


def check_response(name, capture):
    check(len(capture) == 608 and not any(any(p) for p in capture[:96]), "DSP length or prefix")
    peak = 0
    for n, pair in enumerate(capture[96:]):
        gain = impulse_coefficient(name, n)
        for x, y in zip((16384, -8192), pair):
            peak = max(peak, abs(y - trunc(x * gain * 256) // 256))
    # The floating point cascade may cross an adjacent PCM16 quantization boundary.
    check(peak <= (1 if name == "dsp" else 0), f"{name} impulse peak error {peak}")
    print("PASS", name, "512 stereo impulse frames, peak error", peak, "LSB")


def check_loops(report, expected):
    cpu = report["cpu"]
    handler = next(f for f in cpu["functions"] if f["address"] == cpu["callback_address"])
    calls = cpu["callbacks"]
    check(len(calls) == handler["calls"] >= 10, "Callback/BLX count mismatch")
    check(all(s["frames"] == 48 and s["instructions"] == expected for s in calls),
          f"Expected {expected} instructions per callback")
    check(handler["instructions"] == expected * len(calls), "Inconsistent histogram")
    print("PASS", len(calls), "callbacks of", expected, "instructions")


if __name__ == "__main__":
    build("memory")
    check_memory(capture("memory"))
    # Objdump of pinned release builds: setup/epilogue plus two channel loops.
    check_loops(capture("passthrough"), 10 + 2 * 48 * 4)
    check_loops(capture("half"), 11 + 2 * 48 * 6)
    stimulus = OUT / "benchmark.wav"
    wav.write(stimulus, [(16384, -8192)] + [(0, 0)] * 511)
    for name in ("delay", "biquad", "dsp", "overload"):
        build(name)
        if name == "delay":
            delay = capture(name, source=stimulus, reference=stimulus, latency=96+256)
            check(delay["memory"]["banks"]["SDRAM"]["cpu_data_bytes"] == 2048, "Delay memory")
            check(delay["audio"]["comparison"]["passed"], "Delay length or samples")
        else:
            audio = capture(name, source=stimulus)["audio"]
            capture_frames = wav.read(OUT / "profile-capture.wav")
            if name != "overload":
                check_response(name, capture_frames)
            samples = capture_frames[96:]
            if name == "biquad":
                check(samples[:4] == [(4096, -2048), (8192, -4096), (3072, -1536), (-2048, 1024)],
                      "Biquad impulse response")
            elif name == "dsp":
                check(audio["callback_instructions"]["min"] > 10000, "Unexpectedly light load")
                check(any(any(pair) for pair in samples), "Empty all-pass response")
            else:
                check(audio["missed_starts_lower_bound"] > 0, "Expected missed starts")
    print("PASS benchmarks and overloaded negative control")
