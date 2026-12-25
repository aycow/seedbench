# Dimensions in M18.3 world units. Resolution is the exported, not master, size.
SPECS = {
    "seed3": (552, 192, 1380, 480),
    "seed2-dfm": (562, 292, 1405, 730),
    "mount": (84, 84, 256, 256),
    "pot": (80, 80, 384, 384),
    "encoder": (80, 80, 384, 384),
    "push": (36, 36, 144, 144),
    "button": (74, 74, 256, 256),
    "cap": (56, 56, 192, 192),
    "toggle": (70, 70, 256, 256),
    "lever-on": (76, 76, 240, 240),
    "lever-off": (76, 76, 240, 240),
    "footswitch": (76, 76, 256, 256),
    "led": (60, 60, 128, 128),
    "expression": (64, 108, 224, 378),
    "lug": (36, 20, 126, 70),
}
PORTS = {
    "pot": [[54, 0]],
    "adc": [[54, 0]],
    "encoder": [[54, 20], [54, 0], [54, -20]],
    "expression": [[36, 0]],
    "toggle": [[41, 0]],
    "input": [[41, 0]],
    "button": [[44, 0]],
    "led": [[36, 0]],
    "output": [[36, 0]],
    "pwm": [[36, 0]],
}


def pads(seed):
    if seed:
        for i in range(20):
            yield str(1 + i), 241.3 - 25.4 * i, -76.2
        for i in range(20):
            yield str(21 + i), -241.3 + 25.4 * i, 76.2
        yield "LED", 148, -18
    else:
        for bank, x, y in [
            ("A", 235, -100),
            ("B", 165, -100),
            ("C", -235, -100),
            ("D", -235, 100),
            ("E", 235, 100),
        ]:
            for j in range(10):
                a = 25.4 - j % 5 * 12.7
                b = 6.35 if j >= 5 else -6.35
                yield (
                    bank + str(j + 1),
                    x + (-b if x < 0 else a),
                    y + (a if x < 0 else b),
                )
        yield "LED", -106, -72
