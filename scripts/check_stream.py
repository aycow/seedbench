"""Device-free integration test of worker ownership, live inputs and shutdown."""
import json
import time

from run import ROOT, RENODE, artifact, wav
from hardware.board import Board
from hardware.session import Session
from live.engine import Engine, protect
from check_profiles import check


def check_worker():
    config = json.loads((ROOT/"hardware/example.json").read_text())
    with Session(ROOT, RENODE, artifact("controls")) as session:
        board = Board(session, config)
        board.advance(200_000_000)
        session.align()
        engine = Engine(board, 1024, 4096, 1024, monitor=True)
        source, dest = wav.PAIR.pack(8000, -8000)*1024, bytearray(4096)

        def tick():
            engine.callback(source, dest)
            # The synthetic producer can wait outside the audio callback.
            deadline = time.monotonic()+5
            while not engine.output.used and not engine.error and time.monotonic() < deadline:
                time.sleep(.001)
            check(engine.output.used == 1024, engine.error or "Worker timeout")

        engine.start()
        try:
            tick()
            tick()
            check(not any(dest), "Mute failed")
            engine.muted = False
            tick()
            check(dest[-512:] == protect(wav.PAIR.pack(1000, -1000)*128), "Gain or protection")
            engine.set("bypass", True)
            tick()
            tick()
            check(dest[-512:] == protect(source[-512:]), "Running control change")
            engine.set("bypass", False)
            engine.set("gain", .25)
            engine.set("unknown", True)
            tick()
            tick()
            check(dest[-512:] == protect(wav.PAIR.pack(500, -500)*128), "ADC change")
            check(engine.command_error and len(board.events) == 3, "Invalid command handling")
            check(engine.health["instructions"] and engine.health["memory"]["codec_bytes"] == 8192,
                  "Health snapshot")
            engine.muted = True
            tick()
            check(not any(dest), "Re-mute")
        finally:
            engine.stop()
        check(not engine.thread.is_alive() and not engine.underruns and not engine.overruns,
              "Unexpected stall or thread leak")
        print("PASS protected stream, live ADC and bypass, mute, invalid input, orderly stop")


if __name__ == "__main__":
    check_worker()
