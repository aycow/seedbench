"""Device-free lifecycle integration. Interrupt only the synthetic test child."""
import json
import sys
import time
from run import ROOT, RENODE, artifact
from check_profiles import check
from live.controller import Controller


def run():
    with Controller(ROOT, RENODE) as controller:
        config = json.loads((ROOT/"hardware/example.json").read_text())
        info = controller.load(artifact("controls"), config)
        check(controller.layout()["elf"]["sha256"] == info["sha256"], "Layout image mismatch")
        status = controller.start()
        check(status["muted"] and "signal" in status["controls"], "Initial state")
        controller.set("gain", .25)
        controller.mute(False)
        controller.session.proc.terminate()
        controller.session.proc.wait(timeout=5)
        check(controller.telemetry()["state"] == "fault" and controller.engine.muted,
              "Lost process was not detected")
        status = controller.restart()
        check(status["state"] == "ready" and status["muted"] and controller.stream is None,
              "Restart must be muted and device-free")
        controller.set("bypass", True)
        engine = controller.engine
        for _ in range(14):
            engine.callback(bytes(2048), bytearray(2048))
            deadline = time.monotonic()+3
            while engine.produced < engine.callbacks*engine.frames and time.monotonic() < deadline:
                time.sleep(.001)
            check(not engine.error and engine.produced == engine.callbacks*engine.frames, "Missing output")
        status = controller.telemetry()
        check(status["controls"]["bypassLED"]["value"], "Missing output event")
        check(status["health"]["instructions"] and status["health"]["memory"]["managed_bytes"],
              "Missing health")
        controller.stop()
        check(controller.state == "stopped", str(controller.fault))
        controller.load(artifact("passthrough"))
        timer = sys.platform == "win32" and sys.getwindowsversion().build >= 19041
        controller.start(profile=True, timer=timer)
        controller.stop()
        check(controller.report and controller.report["cpu"]["counter_delta"] == 0,
              str(controller.fault))
        print("PASS load, controls, health, process fault, muted restart, reload and profiling")


if __name__ == "__main__":
    run()
