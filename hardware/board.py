"""Deterministic controls. The emulator worker owns Board and Session."""
import heapq
from collections import deque
import itertools
import json
from pathlib import Path
import re

from .seed2 import line, PINS

ANALOG = ("adc", "pot", "expression")
DIGITAL = ("input", "button", "toggle")
OUTPUTS = ("output", "led", "pwm")
FRAME_NS = 2 * 10414


def check_value(kind, value):
    if kind in ANALOG:
        if type(value) not in (int, float) or not 0 <= value <= 1:
            raise ValueError("Analog value must be in [0,1]")
    elif kind == "encoder":
        if type(value) is not int or not 1 <= abs(value) <= 128:
            raise ValueError("Encoder requires 1..128 signed detents")
    elif type(value) is not bool:
        raise ValueError("Digital values must be booleans")


def validate(config):
    if (not isinstance(config, dict) or set(config) != {"version", "controls"}
            or type(config["version"]) is not int or config["version"] != 1
            or not isinstance(config["controls"], list) or len(config["controls"]) > 34):
        raise ValueError("Expected a version 1 controls array")
    used, controls = set(), {}
    for item in config["controls"]:
        if not isinstance(item, dict):
            raise ValueError("Expected a control object")
        name, kind = item.get("id"), item.get("type")
        if not isinstance(name, str) or not re.fullmatch("[A-Za-z][A-Za-z0-9_-]{0,47}", name) or name in controls:
            raise ValueError("Invalid or duplicate control id")
        if kind not in ANALOG+DIGITAL+OUTPUTS+("encoder",):
            raise ValueError("Invalid control type")
        pins = ("a", "b", "push") if kind == "encoder" else ("pin",)
        allowed = set(pins) | {"type", "id"}
        if kind in DIGITAL+ANALOG:
            allowed.add("initial")
            check_value(kind, item.get("initial", 0 if kind in ANALOG else False))
        if kind in DIGITAL+("led",):
            allowed.add("active_low")
            if type(item.get("active_low", False)) is not bool:
                raise ValueError("Invalid polarity")
        if kind == "encoder":
            allowed.add("edge_ms")
            edge = item.get("edge_ms", 3)
            if type(edge) is not int or not 1 <= edge <= 100:
                raise ValueError("Expected 1..100 ms per edge")
        if set(item) - allowed:
            raise ValueError("Unknown fields for " + name)
        for field in pins:
            pin = item.get(field)
            if (not isinstance(pin, str) or pin not in PINS or line(pin) in used
                    or (kind in ANALOG and not pin.startswith("A"))
                    or (pin == "LED" and kind not in OUTPUTS)):
                raise ValueError(f"Unknown, incompatible or reused pin {pin}")
            used.add(line(pin))
        controls[name] = dict(item)
    return controls


class Board:
    def __init__(self, session, config, *, recording=False):
        self.session = session
        self.controls = validate(config)
        self.pending = []
        self.serial = itertools.count()
        self.recording = recording
        self.events = deque(maxlen=65536 if recording else 4096)
        self.evicted = 0
        self.busy = {}
        for name, c in self.controls.items():
            kind = c["type"]
            if kind == "encoder":
                for role in ("a", "b", "push"):
                    session.digital(line(c[role]), True)
            elif kind == "pwm":
                session.watch(line(c["pin"]))
            elif kind not in OUTPUTS:
                self._drive(c, c.get("initial", 0 if kind in ANALOG else False))

    def _drive(self, control, value):
        kind = control["type"]
        if kind in ANALOG:
            self.session.analog(int(control["pin"][1:]), value)
        else:
            low = control.get("active_low", kind in ("toggle", "button"))
            self.session.digital(line(control["pin"]), value != low)

    def schedule(self, control, value, at_ns=None):
        at = self.session.now if at_ns is None else at_ns
        if type(at) is not int or at < self.session.now:
            raise ValueError("Event is in the past or has invalid time")
        if not isinstance(control, str):
            raise ValueError("Expected a control id")
        name, _, push = control.partition(".")
        c = self.controls.get(name)
        if not c or c["type"] in OUTPUTS or ("." in control and
                (push != "push" or c["type"] != "encoder")):
            raise ValueError(f"Unknown or read-only control {control}")
        check_value("button" if push else c["type"], value)
        edges = 4*abs(value) if c["type"] == "encoder" and not push else 1
        if len(self.pending)+edges > 65536:
            raise ValueError("Pending edge queue full")
        if self.recording and len(self.events) == self.events.maxlen:
            raise ValueError("Recording full, command rejected")

        def enqueue(t, pin, level):
            heapq.heappush(self.pending, (t, next(self.serial), pin, level))

        if push:
            enqueue(at, line(c["push"]), not value)
        elif c["type"] == "encoder":
            if at < self.busy.get(name, 0):
                raise ValueError("Encoder turns may not overlap")
            edge = c.get("edge_ms", 3)*1_000_000
            a, b = line(c["a"]), line(c["b"])
            if value > 0:
                a, b = b, a
            for i in range(abs(value)):
                for j, pin in enumerate((a, b, a, b)):
                    enqueue(at+(4*i+j)*edge, pin, j >= 2)
            self.busy[name] = at+4*abs(value)*edge
        else:
            enqueue(at, name, value)
        if len(self.events) == self.events.maxlen:
            self.evicted += 1
        self.events.append(dict(at_ns=at, control=control, value=value))

    def replay(self, events):
        if not isinstance(events, list):
            raise ValueError("Expected a JSON event array")
        for event in events:
            if not isinstance(event, dict) or set(event) != {"at_ns", "control", "value"}:
                raise ValueError("Malformed event")
            if type(event["at_ns"]) is not int:
                raise ValueError("Replay requires integer virtual timestamps")
            self.schedule(**event)

    def save(self, path):
        if self.evicted:
            raise ValueError("Incomplete history, use recording=True from session start")
        Path(path).write_text(json.dumps(sorted(self.events, key=lambda e: e["at_ns"]), indent=2)+"\n")

    def apply(self):
        while self.pending and self.pending[0][0] <= self.session.now:
            _, _, pin, value = heapq.heappop(self.pending)
            if isinstance(pin, str):
                self._drive(self.controls[pin], value)
            else:
                self.session.digital(pin, value)

    def advance(self, duration_ns):
        if type(duration_ns) is not int or duration_ns < 0:
            raise ValueError("Duration must be nonnegative integer nanoseconds")
        end = self.session.now + duration_ns
        self.apply()
        while self.session.now < end:
            limit = min(end, self.pending[0][0]) if self.pending else end
            self.session.advance(min(limit-self.session.now, 10**10))
            self.apply()

    def exchange(self, pcm):
        if len(pcm) % 4:
            raise ValueError("Partial stereo frame")
        self.apply()
        if not self.pending and len(pcm) <= 65536:
            return self.session.exchange(pcm)
        parts = []
        while pcm:
            frames = min(16384, len(pcm)//4)
            if self.pending:
                delta = self.pending[0][0]-self.session.now
                frames = min(frames, (delta+FRAME_NS-1)//FRAME_NS)
            parts.append(self.session.exchange(pcm[:frames*4]))
            pcm = pcm[frames*4:]
            self.apply()
        return b"".join(parts)

    def exchange_into(self, pcm, dest):
        self.apply()
        if self.pending:
            dest[:] = self.exchange(pcm)
        else:
            self.session.exchange_into(pcm, dest)

    def outputs(self):
        result = {}
        for name, c in self.controls.items():
            if c["type"] not in OUTPUTS:
                continue
            pin = line(c["pin"])
            state = self.session.gpio(pin)
            state["value"] = (state["odr"] != c.get("active_low", False)
                              if state["mode"] == "output" else None)
            if c["type"] == "pwm":
                state.update(self.session.pwm(pin))
            result[name] = state
        return result
