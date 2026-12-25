"""Offline functional oracles. The evaluator never drives Renode or writes samples."""

import hashlib, json, re, subprocess
import numpy as np
from catalog import ROOT, OUT, CASES, VARIANTS, image
from exercise import stimulus

BOARDS = ("seed3", "seed2-dfm")
LABELS = ("PASS", "PARTIAL", "FAIL", "UNSUPPORTED", "BUILD_BLOCKED", "NOT_TESTED")
USB = {"A06", "X02", "C04", "X13"}
FAILURES = {
    "C03": "Callback has mutable float** inputs, incompatible with modern libDaisy. See C03-vintage.",
    "C05": "Linker SRAM overflow by 170,720 bytes. See C05-pinned and the interactive alternatives.",
    "C05-pinned": "Same source with its own pinned submodules overflows SRAM by 168,900 bytes.",
    "X09": "DaisyPetal lacks the requested InitMidi and midi members.",
    "X11": "DaisyPetal lacks the requested InitMidi and midi members.",
    "X13": "Missing dsp.h with default paths. See X13-includes.",
}


def result(status, note, **stats):
    return dict(status=status, note=note, metrics=stats)


def check(ok, note, **stats):
    return result("PASS" if ok else "FAIL", note, **stats)


def read(p):
    return json.loads(p.read_bytes())


def estimate(x):
    mag = np.abs(np.fft.rfft((x - x.mean()) * np.hanning(len(x))))
    i = int(mag.argmax())
    return round(48000 * i / len(x), 2)


def analyze(key, board):
    k = VARIANTS.get(key, key)
    w = OUT / key / board
    if not (w.parent / "build.json").exists():
        return result("NOT_TESTED", "Missing build report")
    build = read(w.parent / "build.json")
    if build["status"] != "built":
        expected = {
            "C03": "StartAudio",
            "C05": "overflowed by 170720",
            "C05-pinned": "overflowed by 168900",
            "X09": "InitMidi",
            "X11": "InitMidi",
            "X13": "dsp.h: No such file",
        }
        reason = "Inspect the compiler log. The failure differs from the reference run."
        if key in expected and expected[key] in (w.parent / "build.log").read_text(
            errors="replace"
        ):
            reason = FAILURES[key]
        return result("BUILD_BLOCKED", reason)
    if not (w / "run.json").exists():
        return result("NOT_TESTED", "Missing ARM observation")
    r = read(w / "run.json")
    if "error" in r:
        return result("FAIL", "Harness exception. Inspect the local run report.")
    if (
        not (w / "session.elf").exists()
        or hashlib.sha256((w / "session.elf").read_bytes()).hexdigest()
        != build["sha256"]
    ):
        return result("FAIL", "Executed artifact differs from build")
    e = r["end"]
    if (
        e["instructions"] <= r["boot"]["instructions"]
        or e["halted"]
        or e["exception"] in (3, 4, 5, 6)
    ):
        return result("FAIL", "CPU stopped or faulted", pc=hex(e["pc"]))
    if any(
        e[n] for n in ("tx_errors", "rx_errors", "adc_errors", "overruns", "underruns")
    ):
        return result("FAIL", "SAI or DMA error")
    led = lambda name: [int(o[name]["value"]) for o in r["observations"]]
    if k in USB and not e["slots"]:
        tools = (
            ROOT
            / ".deps/gcc-arm-none-eabi-10-2020-q4-major/bin/arm-none-eabi-addr2line"
        )
        location = subprocess.check_output(
            [str(tools), "-C", "-f", "-e", image(key), hex(e["pc"])], text=True
        ).splitlines()[0]
        return result(
            "UNSUPPORTED" if "USB" in location else "FAIL",
            "USB device initialization blocks the required interface. No simulated USB host.",
            pc=hex(e["pc"]),
            function=location,
            virtual_ms=e["virtual_ns"] // 1000000,
        )
    if k in ("A01", "A07", "E03"):
        seq = led("light")
        changes = [i for i in range(1, len(seq)) if seq[i] != seq[i - 1]]
        ok = len(changes) >= 2
        if k != "E03":
            ok = ok and 4 <= changes[1] - changes[0] <= 6
        if k == "E03":
            ok = ok and 0x24000000 <= e["pc"] < 0x24080000
        return check(
            ok,
            {
                "A01": "PC7 reverses twice at approximately 500 ms intervals.",
                "A07": "TIM5 IRQ callback changes PC7 every 512 system ticks.",
                "E03": "SRAM reset vectors, application PC and LED transitions after modeled handoff.",
            }[k],
            led=seq,
            sample_ms=34 if k == "E03" else 100,
            pc=hex(e["pc"]),
        )
    if k == "A03":
        return check(
            led("level") == [0, 1, 0] and e["adc_words"] > 0,
            "ADC6 endpoints low, high, low drive D28 through the LED driver.",
            output=led("level"),
            samples=e["adc_words"],
        )
    if k == "A04":
        return check(
            led("light") == [0, 0, 1, 0],
            "D28 remains debounced at 2 ms, asserts after a hold and clears on release.",
            led=led("light"),
        )
    if k == "A05":
        colors = [
            "".join(str(int(x["value"])) for x in o.values()) for o in r["observations"]
        ]
        return check(
            colors == ["011011", "101101", "011011"],
            "Forward then reverse detents change both active-low RGB LEDs.",
            rgb_lines=colors,
        )
    if k == "X14":
        # OLED pages 1 and 2 contain four 7x10 glyphs separated by spaces.
        wire = bytes.fromhex(r["serial"]["spi1"])[r["initial_spi_bytes"] :]
        if len(wire) != 2 * 8 * 131:
            return result("FAIL", "Expected two OLED refreshes before the UART timeout")
        screens = []
        for offset in (0, 1048):
            pages = [wire[offset + 131 * i : offset + 131 * (i + 1)] for i in range(8)]
            if any(
                page[:3] != bytes((0xB0 + i, 0, 16)) for i, page in enumerate(pages)
            ):
                return result("FAIL", "Unexpected SPI display addressing")
            screens.append(
                [
                    bytes(
                        a >> 4 | (b & 15) << 4
                        for a, b in zip(pages[1][x : x + 7], pages[2][x : x + 7])
                    ).hex()
                    for x in range(3, 59, 14)
                ]
            )
        ok = (
            len(set(screens[0])) == 4
            and screens[0] == screens[1][::-1]
            and all(int(g, 16) for g in screens[0])
        )
        return check(
            ok,
            "USART1 RX received 1 2 3 4 then 4 3 2 1. Two SPI OLED refreshes show four distinct glyphs in reverse order.",
            glyphs=screens,
        )
    if k in ("A08", "X01"):
        x = r["serial"]["spi1" if k == "A08" else "usart1"]
        return check(
            x.startswith("0001020300010203" if k == "A08" else "000102"),
            (
                "Two four-byte SPI messages."
                if k == "A08"
                else "USART1 TX increments from zero."
            ),
            prefix=x[:128],
        )
    if not r.get("frames"):
        return result(
            "FAIL", "No active audio after bounded initialization.", pc=hex(e["pc"])
        )
    data = (w / "output.raw").read_bytes()
    if hashlib.sha256(data).hexdigest() != r["sha256"]:
        return result("FAIL", "Capture integrity")
    y = np.frombuffer(data, "<i2").reshape(-1, 2).astype(float)
    n = len(y)
    before = r["before"]
    slots = 2 * n + before["slots"] % 2
    if (
        n != r["frames"]
        or e["slot_hz"] != 96029
        or not e["rx_length"]
        or any(
            e[field] - before[field] != slots
            for field in ("slots", "tx_words", "rx_words")
        )
    ):
        return result("FAIL", "SAI slots, rate or DMA transfer count mismatch")
    a, b = y.T
    same = np.array_equal(a, b)
    latency = e["rx_length"] // 2
    dry = stimulus(k, n).astype(float)
    diff = y[latency:] - dry[:-latency]
    if k in ("A02", "E01"):
        err = int(abs(diff).max())
        return check(
            not y[:latency].any()
            and err == 0
            and latency == ({"A02": 8, "E01": 96}[k]),
            "Asymmetric stereo PCM compared sample by sample after two DMA halves.",
            latency_frames=latency,
            peak_error_lsb=err,
            stereo_frames=n - latency,
        )
    if k in ("B01", "E02"):
        f = estimate(a)
        peak = int(abs(a).max())
        return check(
            same
            and abs(f - (440 if k == "B01" else 220)) <= 48000 / n
            and 16380 <= peak <= 16385
            and (k != "E02" or 0x90040000 <= e["pc"] < 0x90800000),
            "Equal stereo half-scale sine. FFT tolerance is one frequency bin."
            + (" QSPI PC after modeled handoff." if k == "E02" else ""),
            peak=peak,
            hz=f,
            pc=hex(e["pc"]),
        )
    absolute = int(np.argmax(a != 0)) + round(before["slots"] / 2)
    if k == "B02":
        t = int(np.argmax(a != 0))
        peak = int(np.argmax(abs(a)) - t)
        return check(
            same
            and abs(absolute - 48000) < 64
            and abs(peak - 7200) < 250
            and not a[t + 24500 :].any(),
            "One-second trigger, 150 ms attack and 350 ms decay to silence.",
            onset=absolute,
            peak_offset=peak,
        )
    if k == "B03":
        spec = abs(np.fft.rfft(y[:8064], axis=0))
        ratios = [round(float(spec[j, 0] / max(1, spec[j, 1])), 3) for j in (42, 420)]
        return check(
            ratios[0] > 1.5 and ratios[1] < 0.3 and abs(estimate(a) - 250) < 6,
            "250 Hz saw. Low-pass dominates at 250 Hz and high-pass at 2.5 kHz.",
            low_high_ratios=ratios,
        )
    if k == "B04":
        t = int(np.argmax(a != 0))
        rho = float(np.corrcoef(a[t : t + 9000], a[t + 36000 : t + 45000])[0, 1])
        return check(
            same and abs(absolute - 48000) < 64 and rho > 0.99,
            "First burst followed by a correlated echo at the specified 750 ms delay.",
            correlation=round(rho, 5),
        )
    if k == "B05":
        return check(
            not same
            and 48000 < absolute < 54000
            and np.std(a[-9000:]) > 200
            and np.std(a - b) > 100,
            "Decorrelated stereo tail persists after the 200 ms source envelope.",
            tail_rms=round(float(np.std(a[-9000:]))),
        )
    if k == "B06":
        width = round(float(np.std(a - b)))
        return check(
            width > 100
            and np.std(a) > 500
            and np.std(b) > 500
            and np.corrcoef(a, b)[0, 1] > 0.4,
            "Stereo chorus has shared drum content and distinct wet channels.",
            difference_rms=width,
        )
    if k == "B07":
        gain = float(np.std(a[50000:55000]) / max(1, np.std(a[36000:40000])))
        return check(
            abs(estimate(b) - 110) < 2 and abs(estimate(a) - 220) < 2 and gain < 0.3,
            "110 Hz key ducks the 220 Hz carrier. Upstream output clips before ducking.",
            duck_ratio=round(gain, 3),
        )
    if k == "B08":
        clip = float(np.mean(abs(a) >= 32765))
        return check(
            same
            and 0.8 < clip < 1
            and abs(estimate(a) - 100) < 4
            and a.min() < 0 < a.max(),
            "Driven oscillator reaches both rails. Severe clipping is present.",
            rail_fraction=round(clip, 3),
        )
    if k == "D01":
        p = w / "pattern.json"
        if not p.exists():
            return result("PARTIAL", "Missing independent post-loop readback")
        pattern = read(p)
        return check(
            len(pattern["values"]) == 10
            and pattern["values"] == pattern["indices"]
            and e["slots"] > 0,
            "Reached audio after the million-word compare loop. Ten independent SDRAM reads matched. The following stress callback is not transparent.",
            bytes=pattern["bytes"],
            last_word=pattern["values"][-1],
            stress_peak_error=int(abs(diff).max()),
        )
    if k == "D03":
        rho = max(
            float(np.corrcoef(a[17500:21000], a[17500 - i : 21000 - i])[0, 1])
            for i in range(7900, 8101)
        )
        return check(
            same
            and rho > 0.995
            and np.std(a[17500:]) > 200
            and len(set(led("red"))) > 1,
            "Record and play a short loop in the five-minute SDRAM allocation. Signal repeats during input silence.",
            correlation=round(rho, 5),
            record_pin=led("red"),
        )
    if k == "X12":
        ratio = float(np.std(a[-5000:]) / max(1, np.std(a[:7000])))
        return check(
            same and np.std(a[:7000]) > 200 and ratio < 0.25 and e["adc_words"] > 0,
            "Six-voice drone on silent input. Raising the inverted gain ADC suppresses output.",
            rms_ratio=round(ratio, 3),
        )
    if k == "X05":
        return check(
            same
            and not a[:1700].any()
            and np.std(a[3000:6000]) > 100
            and np.std(a[14000:]) > 100,
            "Kick and snare buttons generate audio from silence.",
            peak=r["peak"],
        )
    # Independent dry-path oracle, a GPIO transition and a wet response.
    prefix = int(abs(diff[:3750, 0]).max())
    changed = round(float(np.std(diff[9800:13000, 0])))
    tail = round(float(np.std(a[-5000:])))
    ok = (
        prefix == 0
        and changed > 100
        and np.std(a[9800:13000]) > 100
        and e["adc_words"] > 0
    )
    detail = "Bypass matched left input. Footswitch changed output with ADC and LED activity."
    light = led("led1" if k in ("X03", "C03", "X08") else "led2")
    ok = ok and len(set(light)) > 1
    if k in ("C02", "D02", "X07", "X10", "X08"):
        ok = ok and tail > 10
        detail += " Energy persists after the input ends."
    if k == "X08":
        detail += " Recorded four seconds before granular playback."
    return check(
        ok,
        detail,
        bypass_error=prefix,
        difference_rms=changed,
        tail_rms=tail,
        led=light,
    )


if __name__ == "__main__":
    for key in [*CASES, *VARIANTS]:
        for board in BOARDS:
            row = analyze(key, board)
            print(
                key,
                board,
                row["status"],
                row["metrics"] if row["status"] != "PASS" else "",
            )
