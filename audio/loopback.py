"""Generate or analyze a user-recorded two-channel loopback WAV. Never opens a device."""
import argparse
from array import array
import json
import math
from pathlib import Path
import sys
import wave

RATE = 48000
# Barker-13, held four frames per chip. Approximately -30 dBFS.
CODE = tuple(s for s in (1, 1, 1, 1, 1, -1, -1, 1, 1, -1, 1, -1, 1) for _ in range(4))


def generate(path, channel, seconds):
    data = array("h", [0])*(2*RATE)
    for i, chip in enumerate(CODE):
        data[2*(RATE//2+i)+channel] = chip*1024
    if sys.byteorder != "little":
        data.byteswap()
    with Path(path).open("xb") as file, wave.open(file, "wb") as output:
        output.setparams((2, 2, RATE, seconds*RATE, "NONE", "not compressed"))
        for _ in range(seconds):
            output.writeframesraw(data.tobytes())


def peaks(path, threshold):
    # Stream one second at a time with overlap. Keep the strongest absolute
    # correlation in each 100 ms cluster to tolerate filtering and inversion.
    matches = [[], []]
    tail = array("h")
    start = 0
    with wave.open(str(path), "rb") as source:
        if (source.getnchannels(), source.getsampwidth(), source.getframerate()) != (2, 2, RATE):
            raise ValueError("Record two channels of PCM16 at 48 kHz")
        if source.getnframes() > RATE*3600:
            raise ValueError("Analyze at most one hour at a time")
        while raw := source.readframes(RATE):
            data = array("h", raw)
            if sys.byteorder != "little":
                data.byteswap()
            data = tail + data
            stop = max(0, len(data)//2-len(CODE)+1)
            for channel, hits in enumerate(matches):
                samples = data[channel::2]
                for index in range(stop):
                    if abs(samples[index]) < threshold:
                        continue
                    chunk = samples[index:index+len(CODE)]
                    norm = math.sqrt(len(CODE)*sum(v*v for v in chunk))
                    score = sum(v*s for v, s in zip(chunk, CODE))/norm
                    if abs(score) < .75:
                        continue
                    frame = start+index
                    if not hits or frame-hits[-1][0] > RATE//10:
                        hits.append((frame, score))
                    elif abs(score) > abs(hits[-1][1]):
                        hits[-1] = (frame, score)
            tail = data[stop*2:]
            start += stop
    return matches


def analyze(path, threshold, expected):
    refs, replies = peaks(path, threshold)
    pairs = []
    j = 0
    for frame, _ in refs:
        while j < len(replies) and replies[j][0] < frame:
            j += 1
        if j < len(replies) and replies[j][0]-frame < .9*RATE:
            sample, coeff = replies[j]
            pairs.append(dict(reference_frame=frame, return_frame=sample,
                              ms=(sample-frame)*1000/RATE, correlation=coeff))
            j += 1
    if not pairs:
        raise ValueError("No matched markers. Check levels, PCM format and channel order")
    times = sorted(p["ms"] for p in pairs)
    stats = {f"p{p}": times[math.ceil(p*len(times)/100)-1] for p in (50, 95, 99)}
    return dict(expected=expected, reference=len(refs), returned=len(replies),
                matched=len(times), complete=expected == len(times) == len(refs) == len(replies),
                latency_ms=dict(stats, max=times[-1]), pairs=pairs)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["generate", "analyze"])
    parser.add_argument("path", type=Path)
    parser.add_argument("--seconds", type=int, default=60, help="stimulus length / expected marker count")
    parser.add_argument("--channel", choices=["left", "right"], default="left")
    parser.add_argument("--threshold", type=int, default=24, help="minimum absolute PCM16 first sample")
    args = parser.parse_args()
    if not 1 <= args.seconds <= 3590 or not 1 <= args.threshold <= 32767:
        parser.error("Invalid seconds or threshold")
    if args.action == "generate":
        generate(args.path, int(args.channel == "right"), args.seconds)
    else:
        result = analyze(args.path, args.threshold, args.seconds)
        print(json.dumps(result, indent=2))
        if not result["complete"]:
            raise SystemExit(1)
