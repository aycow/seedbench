"""Generate and verify short stereo PCM16 passthrough fixtures."""
import argparse
import math
import struct
import wave
from pathlib import Path

RATE = 48000
PAIR = struct.Struct("<hh")


def generate(path, frames=RATE):
    if frames <= 0:
        raise ValueError("frame count must be positive")
    with wave.open(str(path), "wb") as out:
        out.setparams((2, 2, RATE, 0, "NONE", ""))
        out.writeframes(b"".join(PAIR.pack(
            round(16000 * math.sin(math.tau * 443 * i / RATE)),
            round(12000 * math.cos(math.tau * 997 * i / RATE))
        ) for i in range(frames)))


def write(path, samples, rate=RATE):
    write_pcm(path, b"".join(PAIR.pack(*frame) for frame in samples), rate)


def write_pcm(path, data, rate=RATE):
    if len(data) % PAIR.size:
        raise ValueError("Partial stereo frame")
    with wave.open(str(path), "wb") as dst:
        dst.setparams((2, 2, rate, 0, "NONE", ""))
        dst.writeframes(data)


def sample_rate(path):
    with wave.open(str(path), "rb") as src:
        return src.getframerate()


def profile_rate(path):
    rate = sample_rate(path)
    if rate not in (48000, 96000):
        raise ValueError("Profile input requires 48000 or 96000 Hz stereo PCM16")
    return rate


def read(path, rate=RATE):
    return list(PAIR.iter_unpack(read_pcm(path, rate)))


def read_pcm(path, rate=RATE, *, max_frames=None):
    try:
        with wave.open(str(path), "rb") as src:
            if src.getparams()[:3] != (2, 2, rate):
                raise ValueError(f"{path}: expected stereo PCM16 at {rate} Hz")
            count = src.getnframes()
            if max_frames is not None and count > max_frames:
                raise ValueError(f"Select at most {max_frames} stereo frames at {rate} Hz")
            if not count or count * PAIR.size > Path(path).stat().st_size:
                raise ValueError(f"{path}: empty or truncated WAV")
            data = src.readframes(count)
            if len(data) != count * PAIR.size or src.readframes(1):
                raise ValueError(f"{path}: partial or truncated WAV frame")
            return data
    except (wave.Error, EOFError, struct.error) as exc:
        raise ValueError(f"{path}: invalid WAV header. Choose stereo PCM16 at {rate} Hz") from exc


def compare(reference, capture, latency=0, tolerance=0):
    """Require the entire reference after a declared prefix, with no tail."""
    if latency < 0 or tolerance < 0:
        raise ValueError("latency and tolerance must be nonnegative")
    expected = read(reference)
    actual = read(capture)
    if len(actual) != latency + len(expected):
        raise ValueError(f"expected {latency + len(expected)} frames, got {len(actual)}")
    peak = 0
    for i, (left, right) in enumerate(expected):
        a, b = actual[i + latency]
        error = max(abs(a - left), abs(b - right))
        if error > tolerance:
            raise ValueError(f"reference frame {i}: expected {(left, right)}, got {(a, b)}")
        peak = max(peak, error)
    return peak


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True, dest="command")
    gen = commands.add_parser("generate")
    gen.add_argument("output")
    gen.add_argument("--frames", type=int, default=RATE)
    check = commands.add_parser("compare")
    check.add_argument("reference")
    check.add_argument("capture")
    check.add_argument("--latency", type=int, default=0, help="leading capture frames")
    check.add_argument("--tolerance", type=int, default=0, help="maximum PCM error in LSBs")
    args = parser.parse_args()
    try:
        if args.command == "generate":
            generate(args.output, args.frames)
        else:
            peak = compare(args.reference, args.capture, args.latency, args.tolerance)
            print(f"PASS, peak error {peak} LSB")
    except (ValueError, OSError, wave.Error, EOFError) as exc:
        parser.exit(1, f"FAIL: {exc}\n")


if __name__ == "__main__":
    main()


