"""Exercise both firmware binaries through the simulated PCM3060."""
from run import OUT, LATENCY, artifact, render, wav


def compare(name, source, capture):
    if any(pair != (0, 0) for pair in wav.read(capture)[:LATENCY]):
        raise ValueError(f"{name}: nonzero startup prefix")
    peak = wav.compare(source, capture, latency=LATENCY)
    print(f"PASS {name}, peak error {peak} LSB")


def main():
    OUT.mkdir(exist_ok=True)
    impulse = OUT / "impulse.wav"
    probe = OUT / "probe.wav"
    frames = [(0, 0)] * 2051
    frames[11] = (17000, 0)
    frames[77] = (0, -31111)
    frames[95] = (-32768, 32767)
    frames[96] = (32767, -32768)
    frames[-1] = (1, -1)
    wav.write(impulse, frames)
    render(impulse, probe, name="probe", extra=256)
    captured = wav.read(probe)
    delays = [captured.index(frames[i]) - i for i in (11, 77)]
    print("Measured L/R delay in frames", delays)
    if delays != [LATENCY, LATENCY] or any(any(f) for f in captured[len(frames) + LATENCY:]):
        raise ValueError("Delay changed or nonzero drain")
    silence = OUT / "silence.wav"
    wav.write(silence, [(0, 0)] * 2000)
    tones = OUT / "tones.wav"
    wav.generate(tones, 48000)
    for source in [impulse, silence, tones]:
        capture = OUT / (source.stem + "-capture.wav")
        render(source, capture, name=source.stem)
        compare(source.stem, source, capture)

    if artifact("passthrough").read_bytes() == artifact("half").read_bytes():
        raise ValueError("Same binary for both variants")
    half = OUT / "half-capture.wav"
    render(tones, half, "half", "half")
    reference = OUT / "half-reference.wav"
    wav.write(reference, [(l // 2, r // 2) for l, r in wav.read(tones)])
    compare("half", reference, half)
    try:
        wav.compare(tones, half, latency=LATENCY)
    except ValueError:
        print("PASS unity comparison rejected half-gain capture")
    else:
        raise ValueError("Host loopback suspected")


if __name__ == "__main__":
    main()
