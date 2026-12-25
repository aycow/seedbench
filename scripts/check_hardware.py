"""Synthetic controls through the real libDaisy ADC, switches, encoder and GPIO."""
import json
import re
from build import build, ROOT, RENODE, LIB
from run import artifact, OUT, wav
from check_profiles import check
from hardware.board import Board
from hardware.session import Session
from hardware.seed2 import ANALOG, CHANNELS, PINS, PADS


def check_pins():
    header = (LIB/"src/daisy_seed.h").read_text()
    pins = {name: port + number for name, port, number in
            re.findall(r"Pin (D\d+)\s*=\s*Pin\(PORT([A-I]), (\d+)\)", header)}
    aliases = dict(re.findall(r"Pin (A\d+)\s*=\s*(D\d+);", header))
    check(len(pins) == len(set(PADS)) == 33 and len(aliases) == 14, "DFM pin count")
    for name, port in pins.items():
        check(PINS[name] == port, name)
    source = (LIB/"src/per/adc.cpp").read_text()
    adc = {port + number: int(index) for index, port, number in
           re.findall(r"PIN_CHN_(\d+)\s*=\s*Pin\(PORT([A-I]), (\d+)\)", source)}
    repl = (ROOT/"platforms/controls.repl").read_text()
    wired = dict(re.findall(r"analog(\d+): Analog.Potentiometer @ adc1 (\d+)", repl))
    for i, pin in enumerate(ANALOG):
        name = f"A{i}"
        check(aliases[name] == f"D{pin}" and
              int(wired[str(i)]) == CHANNELS[i] == adc[pins[aliases[name]]], name)
    led = (LIB/"src/daisy_seed.cpp").read_text()
    check("SEED_LED_PORT = PORTC;" in led and re.search(r"SEED_LED_PIN\s*=\s*7;", led)
          and PINS["LED"] == "C7", "Seed LED")
    print("PASS all digital pins, ADC aliases, channels, platform wiring and LED")

ACTIONS = [(None, None, 1000), ("gain", .25, 500), ("pedal", .25, 250),
           ("dial", 1, 375), ("dial", -1, 250), ("bypass", True, 8000),
           ("mute", True, 0), ("mute", False, 8000), ("bypass", False, 250),
           ("dial.push", True, 0), ("dial.push", False, 0)]


def check_scan():
    build("adcscan")
    sources = [dict(id=f"p{i}", type="adc", pin=f"A{i}", initial=(i+1)/16) for i in range(14)]
    with Session(ROOT, RENODE, artifact("adcscan")) as s:
        board = Board(s, dict(version=1, controls=sources))
        board.advance(200_000_000)
        start = s.stats()
        board.advance(40_000_000)
        check(s.stats()["adc_words"] - start["adc_words"] == 20*14,
              "Expected 20 scans of 14 channels in 40 ms")
        s.align()
        for reverse in (False, True):
            if reverse:
                for i in range(14):
                    board.schedule(f"p{i}", (14-i)/16)
            raw = board.exchange(wav.PAIR.pack(16384, -8192)*1024)
            pairs = list(wav.PAIR.iter_unpack(raw))[-280:]
            first = min(range(14), key=lambda i: pairs[i][0])
            for offset, (left, right) in enumerate(pairs):
                k = ((first-offset if reverse else offset-first) % 14)+1
                # STM32_ADC_Common truncates source microvolts to whole mV
                # before rounding to 16 bits. GetFloat divides by 65536.
                mv = 3300*k//16
                code = round(mv*65535/3300)
                check((left, right) == (code//4, -code//8),
                      f"ADC sequencing at {offset}, expected step {k}, got {(left, right)}")
        stats = s.stats()
        check(stats["adc_length"] == 14 and stats["adc_errors"] == 0, "14-channel DMA")
        check(b"before the last sequence finished" not in s.log.read_bytes(), "Overlapping scans")
        print("PASS forward and reverse A0..A13 gain sequences", stats)


def run(replay=False):
    path = OUT / "controls.events.json"
    pcm = wav.PAIR.pack(8000, -8000)*1024
    captures = []
    with Session(ROOT, RENODE, artifact("controls")) as s:
        board = Board(s, json.loads((ROOT/"hardware/example.json").read_text()))
        board.advance(200_000_000)
        s.align()
        if replay:
            board.replay(json.loads(path.read_text()))
        for control, value, level in ACTIONS:
            if control and not replay:
                board.schedule(control, value)
            data = board.exchange(pcm)
            out = board.outputs()
            captures.append((data, out))
            print(s.now, control, value, wav.PAIR.unpack(data[-4:]), flush=True)
            check(data[-4*128:] == wav.PAIR.pack(level, -level)*128, "Unexpected gain")
            check(out["signal"]["value"] == (level != 0), "GPIO output")
            check(out["bypassLED"]["value"] == (5 <= len(captures)-1 <= 7), "LED state")
            check(abs(out["pulse"]["duty"]-.5) < .02, "Pulse duty")
        stats = s.stats()
        check(stats["adc_words"] > 200 and stats["adc_errors"] == 0, "ADC DMA")
        check(stats["tx_words"] == stats["rx_words"]+1 and stats["slots"] == stats["rx_words"],
              "Audio DMA")
        if not replay:
            board.save(path)
        print(stats)
        return captures, stats


if __name__ == "__main__":
    check_pins()
    build("controls")
    check(run() == run(True), "Replay diverged")
    print("PASS GPIO, ADC, buttons, encoder, PWM, feedback and exact replay")
    check_scan()
