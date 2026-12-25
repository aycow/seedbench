"""Virtual hardware assembled from upstream board pin declarations."""

from catalog import CASES, HH
from math import ceil

COLORS = "#55ddc4 #70aeff #f6b85e #c5a0ff #ff8179 #b7dc74 #f69cc9".split()


def controls(k):
    out = []

    def part(name, kind, pin, **kw):
        out.append(dict(id=name, type=kind, pin=pin, **kw))

    def pot(n, v):
        part("knob" + str(n), "pot", "A" + str(n), initial=v)

    def switch(name, n):
        part(name, "button", "D" + str(n))

    if k in ("A01", "A04", "A07", "E03"):
        part("light", "led", "LED")
    if k == "A03":
        pot(6, 0)
        part("level", "pwm", "D28")
    if k == "A04":
        switch("press", 28)
    if k == "A05":
        out.append(
            dict(id="dial", type="encoder", a="D26", b="D25", push="D13", edge_ms=4)
        )
        for n, pin in enumerate([20, 19, 18, 17, 24, 23]):
            part("color" + str(n), "led", "D" + str(pin))
    if k == "X02":
        out.append(dict(id="dial", type="encoder", a="D20", b="D16", push="D19"))
    if k == "X05":
        switch("kick", 28)
        switch("snare", 27)
    if k == "D03":
        switch("record", 28)
        switch("play", 27)
        pot(6, 1)
        part("red", "led", "D17")
    if k == "X12":
        for n in [2, 3, 4, 5, 6, 7, 1, 0]:
            pot(n, 0.36 if n > 1 else 0.55)
    if CASES[k].startswith(HH) or k in ("X03", "C03", "C05", "X08", "X09", "X11"):
        for n, v in enumerate([0.5, 0.45, 0.32, 0.4, 0.45, 0.53], 1):
            pot(n, v)
        # FunBox indexes DaisyPetal switches 0/1. Terrarium uses 4/5.
        fun = CASES[k].startswith("FunBox/")
        switch("left", 8 if fun else 25)
        switch("right", 9 if fun else 26)
        part("led1", "led", "D22")
        part("led2", "led", "D23")
    return dict(version=1, controls=out)


def project(k, build, board="seed3"):
    parts = []
    items = controls(k)["controls"]
    for i, c in enumerate(items):
        kind = c["type"]
        v = c.get("initial", 0 if kind == "encoder" else False)
        pins = [c[t] for t in (["a", "b", "push"] if kind == "encoder" else ["pin"])]
        side = 1 if i % 2 else -1
        rows = ceil((len(items) - i % 2) / 2)
        label = c["id"].capitalize()
        if k == "X12":
            label = ["Voice " + str(i + 1), "Parameter", "Gain"][0 if i < 6 else i - 5]
        parts.append(
            dict(
                id=c["id"],
                type=kind,
                label=label,
                initial=v,
                value=v,
                rotation=0,
                x=420 * side,
                y=(i // 2 - (rows - 1) / 2) * 152,
                edge=c.get("edge_ms", 3),
                wires=[
                    dict(pin=p, color=COLORS[(i + j) % 7], points=[])
                    for j, p in enumerate(pins)
                ],
            )
        )
    return dict(
        version=1,
        name=CASES[k].split("/")[-1],
        board=board,
        hash=build["sha256"],
        firmware=build["elf"],
        audioFile="demo",
        grid=True,
        tail=96,
        frames=512,
        blocks=4,
        parts=parts,
        view="Functional",
        help="External ARM example",
        prefs={},
    )
