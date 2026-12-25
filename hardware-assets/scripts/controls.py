"""Generic electromechanical parts. Dimensions use 0.2 mm per scene unit."""

from math import cos, pi, sin

import bpy
from studio import bevel, box, disc, lathe, ring, stripe


def hexnut(r, z):
    ring(0, 0, z - 2.5, r + 1, 13, 2, "Aluminium", 0.55)
    # A through-bore, six flats and a chamfered face.
    o = lathe(
        0,
        0,
        [(r, z - 2), (r, z + 2), (r - 2, z + 4), (r * 0.62, z + 4), (r * 0.62, z - 2)],
        "Nickel",
        6,
        smooth=False,
        phase=pi / 6,
    )
    bevel(o, 0.42)
    ring(0, 0, z + 3.5, r * 0.744, r * 0.55, 1.62, "Turned", 0.48, 144)
    ring(0, 0, z + 4, r * 0.54, 8, 6, "Aluminium")
    for i in range(4):
        ring(0, 0, z + 3.8 + i, r * 0.55, 9, 0.72, "Nickel", 0.3)
    disc(0, 0, z + 6, 8, 6, "Graphite")


def lug():
    bpy.context.scene.camera.location.x = -8
    box(-14, 0, 1, 17, 13.8, 2, "Bakelite", 0.92)
    box(-12, 0, 2, 16, 11.5, 2.55, "Copper", 0.77)
    box(-11.7, 0, 3, 16, 9, 1.8, "Solder", 0.78)
    ring(0, 0, 2, 7.4, 3.6, 5, "Nickel", 0.95)
    ring(0, 0, 4, 5.9, 3.4, 2, "ENIG", 0.46)
    for x in [-16, -13.6, -11.2]:
        box(x, 0, 4, 1.6, 10, 1.3, "Aluminium", 0.4)


def mount():
    disc(0, 0, 3, 32, 6, "Graphite", 0.85)
    box(0, 0, 6, 56, 56, 3, "Bakelite", 1.4)
    for x in [-23, 23]:
        for y in [-23, 23]:
            disc(x, y, 8, 3.4, 2, "Solder")
    hexnut(32, 10)


def pot():
    # Scalloped molded side, radiused rim, shallow dish and fine concentric lands.
    lathe(
        0,
        0,
        [
            (35, 0),
            (36, 1),
            (36, 7),
            (35.05, 9.3),
            (33.15, 11.3),
            (30.7, 11.8),
            (30, 12),
            (0.01, 12),
            (0.01, 0),
        ],
        "Carbon ABS",
        512,
        64,
        0.56,
    )
    ring(0, 0, 11.9, 31.5, 29, 0.95, "Rubber", 0.27)
    lathe(
        0,
        0,
        [
            (29.85, 11.8),
            (29.8, 12.5),
            (29.3, 13),
            (28, 13.6),
            (25, 13.9),
            (23, 14.4),
            (18, 15.1),
            (11, 15.76),
            (5, 16.05),
            (0, 16.13),
            (0.01, 11.8),
        ],
        "Carbon ABS",
        160,
    )
    for r in (26.6, 27.8):
        ring(0, 0, 14.06 - (r - 25) * 0.08, r, r - 0.16, 0.12, "Grip", 0.05, 144)


def encoder():
    disc(0, 0, 2, 37, 4, "Rubber", 0.8)
    lathe(
        0,
        0,
        [(36, 2), (36.4, 5), (36.2, 7), (33, 10), (31, 10.2), (30, 10), (30, 2)],
        "Graphite",
        768,
        96,
        0.42,
    )
    ring(0, 0, 10, 32, 29.5, 1, "Nickel", 0.45)
    ring(0, 0, 9.8, 31.1, 15.7, 2.2, "Turned", 0.48, 144)
    # Two machined lands. Dense subpixel rings alias at fit-to-window.
    for r in (18.2, 28.8):
        ring(0, 0, 10.935, r, r - 0.29, 0.11, "Aluminium", 0.052, 144)
    ring(0, 0, 10.96, 17.05, 16.48, 0.25, "Nickel", 0.1, 144)
    disc(0, 0, 6, 17.6, 8, "Oxide")


def push():
    lathe(
        0,
        0,
        [
            (15, 1),
            (15.7, 3),
            (15.4, 5),
            (14.3, 6),
            (12, 6.7),
            (1, 7.6),
            (0.01, 7.6),
            (0.01, 1),
        ],
        "Carbon ABS",
        96,
    )
    ring(0, 0, 6.75, 11, 10.4, 0.25, "Grip")


def button():
    box(0, 0, 3, 64, 64, 6, "Carbon ABS", 2)
    box(0, 0, 7, 61, 61, 3, "Graphite", 1.2)
    for x in [-25, 25]:
        for y in [-25, 25]:
            disc(x, y, 9, 3.7, 2, "Nickel", 0.5)
            for a in [0, pi / 2]:
                box(x, y, 10.1, 4.5, 1, 0.35, "Oxide", 0.1, a + 0.3)
    ring(0, 0, 10, 34, 25, 6, "Carbon ABS", 1.7)
    ring(0, 0, 13, 31.5, 29.6, 1.5, "Aluminium", 0.55)
    disc(0, 0, 8, 28, 4, "Oxide")


def cap():
    lathe(
        0,
        0,
        [
            (25, 0),
            (26, 3),
            (26, 6),
            (25.1, 8.4),
            (24, 9.2),
            (22, 10.7),
            (20, 11.1),
            (17, 11),
            (12, 10.4),
            (6, 10.05),
            (0, 10),
            (0.01, 0),
        ],
        "Cap",
        144,
    )


def toggle():
    box(0, 0, 3, 46, 59, 6, "Carbon ABS", 2)
    for y in (-25, 25):
        box(0, y, 7, 41, 4, 3, "Nickel", 0.7)
    hexnut(30, 7)
    ring(0, 0, 14, 16, 11, 4, "Nickel", 0.6)
    disc(0, 0, 16, 11, 3, "Oxide")
    ring(0, 0, 17.5, 11, 8.85, 1.9, "Graphite", 0.68)
    ring(0, 0, 16, 16.2, 14.8, 1, "Aluminium", 0.42)


def lever(direction):
    o = lathe(
        0,
        0,
        [
            (8, 0),
            (9, 3),
            (6, 10),
            (5.5, 16),
            (6.2, 27),
            (7.8, 36),
            (8.2, 43),
            (7.6, 45),
            (6.5, 46),
            (4, 46.8),
            (0.3, 47),
            (0.01, 47),
            (0.01, 0),
        ],
        "Nickel",
        96,
    )
    o.rotation_euler.x = direction * 0.62
    for z, r in [(9, 6.6), (11, 6.3), (41, 8.28)]:
        lip = ring(0, 0, z, r, r - 0.82, 1, "Graphite" if z < 15 else "Aluminium", 0.27)
        lip.rotation_euler.x = o.rotation_euler.x


def stomp():
    hexnut(31, 5)
    ring(0, 0, 14, 21, 16, 10, "Nickel", 1.25)
    disc(0, 0, 15, 17, 6, "Oxide")
    disc(0, 0, 20, 14, 7, "Turned", 1.1)
    disc(0, 0, 25, 21, 7, "Nickel", 2.3)
    for i in range(6):
        ring(0, 0, 28.5, 6 + i * 2, 5 + i * 2, 0.4, "Aluminium", 0.15)


def led():
    disc(0, 0, 2, 27, 4, "Rubber", 1)
    ring(0, 0, 5, 25.5, 18, 5, "Nickel", 1)
    ring(0, 0, 7, 22.8, 18, 3, "Graphite", 0.55)
    disc(0, 0, 5, 19, 4, "Resin")
    for x, w in [(-8, 10), (7, 5)]:
        box(x, 0, 8, w, 18, 2, "Solder", 0.8)
    disc(-5, 0, 10, 5, 2, "Aluminium", 0.7)
    box(-5, 0, 11, 2, 2, 0.7, "Silk")
    stripe(-5, 0, 6, 3, 11, 0.45, 0.3, "ENIG")
    lathe(
        0,
        0,
        [(18, 8), (18.5, 11), (18.5, 13)]
        + [
            (18.5 * cos(i * pi / 40), 13 + 18.5 * sin(i * pi / 40))
            for i in range(1, 20)
        ]
        + [(0.18, 31.5), (0.01, 31.5), (0.01, 8)],
        "Lens",
        128,
    )


def pedal():
    box(0, 0, 2, 50, 100, 4, "Rubber", 1.9)
    box(0, 0, 6, 48, 98, 7, "Graphite", 2.4)
    for x in [-23, 23]:
        box(x, 0, 10, 4, 83, 4, "Aluminium", 1.5)
        box(x, 10, 11, 12, 16, 10, "Graphite", 1.6)
        box(x, 10, 16, 11, 10, 2, "Nickel", 0.88)
        box(x, 10, 17, 9, 7, 2, "Graphite", 0.73)
    box(0, 0, 13, 42, 94, 8, "Carbon ABS", 3.5)
    box(0, 0, 18, 37, 88, 4, "Rubber", 1.9)
    for i in range(19):
        y = -40 + i * 4.3
        for sign in [-1, 1]:
            box(
                sign * 8.6, y + sign * 0.1, 20, 15.6, 2.5, 1.8, "Grip", 0.6, sign * 0.13
            )
    for x in (-23, 23):
        disc(x, 10, 18, 3.4, 2, "Turned", 0.52, 36)
        box(x, 10, 19, 5.0, 0.85, 0.35, "Oxide", 0.16, 0.6)
    for x in [-17, 17]:
        box(x, 0, 20, 1, 82, 1, "Grip", 0.4)


BUILD = {
    "mount": mount,
    "pot": pot,
    "encoder": encoder,
    "push": push,
    "button": button,
    "cap": cap,
    "toggle": toggle,
    "lever-on": lambda: lever(-1),
    "lever-off": lambda: lever(1),
    "footswitch": stomp,
    "led": led,
    "expression": pedal,
    "lug": lug,
}
