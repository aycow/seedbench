"""Persistent 48 kHz duplex device session. Read JSON commands from stdin."""
import argparse
import json
from pathlib import Path
import sys
import threading

from run import artifact, RENODE, ROOT
from live.controller import Controller
from live.engine import SIZES


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", nargs="?", default="passthrough")
    parser.add_argument("--devices", action="store_true")
    parser.add_argument("--input", type=int)
    parser.add_argument("--output", type=int)
    parser.add_argument("--frames", type=int, choices=SIZES, default=512)
    parser.add_argument("--capacity", type=int)
    parser.add_argument("--prebuffer", type=int)
    parser.add_argument("--adaptive", action="store_true", help="Reduce refill target after a gap")
    parser.add_argument("--timer", action="store_true", help="Request 1 ms timers in Renode on recent Windows")
    parser.add_argument("--profile", type=Path, help="New JSON profile file, exported on clean stop")
    parser.add_argument("--boot-ms", type=int, default=200)
    parser.add_argument("--config", type=Path)
    parser.add_argument("--record", type=Path)
    parser.add_argument("--replay", type=Path)
    args = parser.parse_args()
    if args.devices:
        from live.devices import devices
        print(json.dumps(devices(), indent=2))
        return
    if None in (args.input, args.output) or min(args.input, args.output) < 0:
        parser.error("Select both --input and --output device IDs using --devices")
    for path in (args.record, args.profile):
        if path and (path.suffix.lower() != ".json" or path.exists()):
            parser.error("Choose unused JSON paths for recording and profiling")
    if args.record and args.profile and args.record.resolve() == args.profile.resolve():
        parser.error("Use distinct paths for recording and profiling")
    elf = Path(args.target) if args.target.lower().endswith(".elf") else artifact(args.target)
    config = json.loads(args.config.read_text()) if args.config else dict(version=1, controls=[])
    with Controller(ROOT, RENODE) as controller:
        controller.load(elf, config)
        controller.start(frames=args.frames, capacity=args.capacity, prebuffer=args.prebuffer,
                         adaptive=args.adaptive, boot_ms=args.boot_ms, recording=bool(args.record),
                         replay=json.loads(args.replay.read_text()) if args.replay else None,
                         profile=bool(args.profile), timer=args.timer)
        finished = threading.Event()

        def commands():
            try:
                for text in sys.stdin:
                    try:
                        event = json.loads(text)
                        if event == {"quit": True}:
                            break
                        if isinstance(event, dict) and set(event) == {"mute"} and type(event["mute"]) is bool:
                            controller.mute(event["mute"])
                        elif isinstance(event, dict) and set(event) == {"control", "value"}:
                            controller.set(**event)
                        else:
                            raise ValueError("Expected mute, control/value or quit")
                    except Exception as error:
                        print(json.dumps(dict(error=str(error))), flush=True)
            finally:
                finished.set()

        try:
            latency = controller.open_devices(args.input, args.output)
            print(json.dumps(dict(ready=True, muted=True, latency_s=latency)), flush=True)
            threading.Thread(target=commands, daemon=True).start()
            while not finished.wait(.5):
                status = controller.telemetry()
                print(json.dumps(status), flush=True)
                if status["fault"]:
                    break
        finally:
            controller.stop(args.record)
        print(json.dumps(controller.telemetry()))
        if controller.fault:
            raise RuntimeError(controller.fault)
        if args.profile:
            with args.profile.open("x") as output:
                json.dump(controller.report, output, indent=2)


if __name__ == "__main__":
    main()
