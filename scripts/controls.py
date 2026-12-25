"""Run a control panel as a JSON-lines command stream, without audio hardware."""
import argparse
import json
from pathlib import Path
import sys

from run import ROOT, RENODE, artifact
from hardware.board import Board
from hardware.session import Session


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", nargs="?", default="controls")
    parser.add_argument("--config", type=Path, default=ROOT/"hardware/example.json")
    parser.add_argument("--record", type=Path)
    parser.add_argument("--replay", type=Path)
    parser.add_argument("--duration-ms", type=int)
    args = parser.parse_args()
    elf = Path(args.target) if args.target.lower().endswith(".elf") else artifact(args.target)
    if args.record and (args.record.suffix.lower() != ".json" or args.record.exists()):
        parser.error("Choose a new JSON recording path")
    config = json.loads(args.config.read_text())
    with Session(ROOT, RENODE, elf) as session:
        board = Board(session, config, recording=bool(args.record))
        if args.replay:
            board.replay(json.loads(args.replay.read_text()))

        def report():
            print(json.dumps(dict(stats=session.stats(), outputs=board.outputs())), flush=True)

        if args.duration_ms is not None:
            board.advance(args.duration_ms*1_000_000)
            report()
        else:
            board.advance(200_000_000)
            report()
            for line in sys.stdin:
                try:
                    command = json.loads(line)
                    if command == {"quit": True}:
                        break
                    if "control" in command:
                        board.schedule(**command)
                    board.advance(0 if "control" in command else command["advance_ns"])
                    report()
                except (TypeError, KeyError, ValueError) as error:
                    print(json.dumps(dict(error=str(error))), flush=True)
        if args.record:
            board.save(args.record)


if __name__ == "__main__":
    main()
