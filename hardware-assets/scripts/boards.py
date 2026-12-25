"""Original connector-face geometry. 1 Blender unit = 0.1 mm."""

from math import cos, pi, sin, tau

from layout import pads
from studio import bevel, box, disc, mark, mesh, put, ring, stripe


def outline(x, y, w, h, stroke=0.7):
    for i in [-1, 1]:
        box(x, y + i * h / 2, 0.26, w + stroke, stroke, 0.12, "Silk")
        box(x + i * w / 2, y, 0.26, stroke, h, 0.12, "Silk")


def chip(x, y, w, h, t, label, code=None):
    # Substrate ledge, beveled transfer-molded body and recessed orientation pip.
    box(x, y, 1.14, w, h, 1.3, "Oxide", 0.55, name=label + " substrate")
    box(x, y, t * 0.5 + 1.15, w - 1.25, h - 1.25, t - 1.2, "Epoxy", 2.1, name=label)
    outline(x, y, w + 3, h + 2, 0.58)
    u, v = x - w * 0.395, y - h * 0.404
    ring(u, v, t + 0.585, 2.52, 1.98, 0.27, "Graphite", 0.115)
    disc(u, v, t + 0.585, 2.01, 0.19, "Oxide", 0.08)
    # Only descriptive markings, no imaginary traceability or date codes.
    mark(x, y - 3.5, t + 0.635, label, min(10.8, w * 0.148), "Laser")
    if code:
        mark(x, y + 6, t + 0.635, code, min(6.6, w * 0.124), "Laser")


def part(x, y, vertical=False, material="Ceramic", size=1):
    a, b = (0, 1) if vertical else (1, 0)
    w, h = (5, 9) if vertical else (9, 5)
    s = size
    box(x, y, 2 * s, w * s, h * s, 3.6 * s, material, 0.85 * s)
    for i in [-1, 1]:
        xx, yy = x + a * i * 4 * s, y + b * i * 4 * s
        # Rounded solder toe extends beyond the tin end termination.
        box(
            xx + a * i * 1.14 * s,
            yy + b * i * 1.14 * s,
            1.16 * s,
            (5.6 - a * 2.45) * s,
            (5.6 - b * 2.45) * s,
            2.12 * s,
            "Solder",
            0.99 * s,
        )
        box(
            xx,
            yy,
            0.81 * s,
            (5 - 1 * a) * s,
            (5 - 1 * b) * s,
            1.45 * s,
            "Solder",
            0.58 * s,
        )
        box(
            xx,
            yy,
            2.4 * s,
            (5 - 3 * a) * s,
            (5 - 3 * b) * s,
            3.4 * s,
            "Aluminium",
            0.46 * s,
        )


def holes(pcb, drills, cut):
    verts = []
    faces = []
    for x, y, r in drills:
        offset = len(verts)
        for z in [-21, 3]:
            for k in range(48):
                verts.append((x + r * cos(tau * k / 48), -y + r * sin(tau * k / 48), z))
        for i in range(48):
            a = offset + i
            b = offset + (i + 1) % 48
            faces.append((a, b, b + 48, a + 48))
        faces.append(tuple(range(offset + 47, offset - 1, -1)))
        faces.append(tuple(range(offset + 48, offset + 96)))
    tool = put(mesh("Drills", verts, faces, "Nickel"), "Drill pattern", 0, 0, 0)
    for obj in [tool, box(277, 0, -8, 39, 100, 30, "Nickel", 0.6)] if cut else [tool]:
        obj.hide_render = True
        obj.display_type = "WIRE"
        obj.hide_set(True)
        m = pcb.modifiers.new("Physical cut", "BOOLEAN")
        m.operation = "DIFFERENCE"
        m.solver = "EXACT"
        m.object = obj
    bevel(pcb, 0.4)


def usb(seed):
    # DFM is an underside connector seen through the edge relief.
    x = 232 if seed else 244
    z = 1 if seed else -45
    w = 77 if seed else 54
    h = 83.4 if seed else 74
    for i in (-1, 1):
        for d in (-23, 19):
            box(x + d, i * (h / 2 + 1), z + 6, 11, 9, 13, "Solder", 1.1)
            box(x + d, i * (h / 2 + 1), z + 13, 8, 6, 2, "Nickel", 0.51)
        box(x, i * (h / 2 - 2), z + 14, w, 4, 28, "Nickel", 1.65)
    box(x, 0, z + 1, w, h - 3, 2, "Aluminium", 0.8)
    box(x - 4, 0, z + 15, w - 6, h - 8, 6, "Oxide", 1)
    for j in range(12 if seed else 5):
        y = (j - (5.5 if seed else 2)) * 5
        box(x + 8, y, z + 18.2, w * 0.55, 2.25, 0.65, "ENIG", 0.27)
        box(x - w / 2 - 2, y, z + 2, 11, 2.6, 3, "Solder", 0.49)
    box(x - 2, 0, z + 27.5, w - 4, h, 5, "Aluminium", 2.25)
    for side in (-1, 1):
        box(x - 2, side * (h / 2 - 3.25), z + 30, w - 8, 1.12, 0.55, "Nickel", 0.25)
        for dx in (-24, 18):
            box(x + dx, side * (h / 2 + 1.8), z + 13, 7.9, 5, 8, "Nickel", 1.2)
            box(x + dx, side * (h / 2 + 2.8), z + 17, 4.7, 1.6, 1.2, "Graphite", 0.45)
    box(x + w / 2 - 2, 0, z + 26, 4, h - 1, 7, "Nickel", 1.9)
    # Rolled shell seam and stamped spring flaps
    box(x + 5, 0, z + 30.1, 0.85, h - 7, 0.45, "Graphite", 0.21)
    for y in (-24, -8, 8, 24):
        box(x + 4, y, z + 30.32, 6, 6, 0.55, "Nickel", 0.26)
        box(x + 4, y, z + 30.62, 5.5, 5.2, 0.38, "Aluminium", 0.16)
    box(x + w / 2 - 4, 0, z + 30, 0.94, h - 4, 1.1, "Graphite", 0.38)
    for sign in [-1, 1]:
        box(x + 18, sign * 14, z + 30.2, 12, 8, 0.4, "Graphite", 0.15)
        box(x + 17, sign * 14, z + 30.6, 11, 7.1, 0.63, "Aluminium", 0.29)
        for j in (0, 1):
            xx = x - w * 0.31 + 13 * j
            box(xx, sign * 16, z + 30.1, 6, 12, 0.29, "Oxide", 0.12)
            box(xx - 1, sign * 16, z + 30.36, 3.6, 11, 0.33, "Graphite", 0.16)
        box(x + 2, sign * 37, z + 30.28, w * 0.8, 0.5, 0.45, "Nickel")


def assemble(seed):

    w, h = (510, 180) if seed else (550, 280)
    board = box(0, 0, -8, w, h, 16, "Black mask", name="FR4 • 1.6 mm")
    drill = []
    contacts = list(pads(seed))
    for pad, x, y in contacts[:-1]:
        if seed:
            drill.append((x, y, 5.15))
            ring(x, y, 0.15, 8.68, 5.2, 0.23, "Oxide", 0.085)
            ring(x, y, 0.39, 7.65, 5.15, 0.45, "ENIG", 0.135)
            ring(x, y, 0.54, 5.66, 5.09, 0.28, "ENIG", 0.11)
            ring(x, y, -7.83, 5.22, 4.91, 16.32, "Copper", 0.12)
            if pad == "1":
                outline(x, y, 18, 18, 1.15)
        else:
            box(x, y, 4, 12.5, 12.5, 8, "Carbon ABS", 1.15)
            box(x, y, 8, 8.5, 8.5, 2, "Oxide", 0.55)
            box(x, y, 10, 4.95, 4.95, 7, "ENIG", 0.95)
            box(x, y, 13.5, 3.2, 3.2, 0.4, "ENIG", 0.18)
    for i in range(2):
        for j in range(6 if seed else 5):
            x = 163 + i * 12.7 if seed else -260 + i * 12.7
            y = (j - 2.5) * 12.7 if seed else j * 12.7 - 16
            drill.append((x, y, 3.25))
            ring(x, y, 0.3, 5.45, 3.25, 0.5, "ENIG", 0.18)
    holes(board, drill, not seed)
    # Side illumination catches the beveled edge of the mask.
    for sign in (-1, 1):
        box(0, sign * (h / 2 - 0.64), 0.04, w - 1, 0.55, 0.15, "Glass edge", 0.05)

    # Illustrative groups under the mask. Leave annular rings and drill fields clear.
    def fan(x, y, direction, vertical, lanes, run, throw):
        for i in range(lanes):
            yy = y + vertical * i * 3.35
            corner = x + direction * (run - i * 1.42)
            end = corner + direction * throw
            last = yy + vertical * throw
            stripe(x, yy, corner, yy, 0.08, 1.45, 0.095, "Under mask")
            stripe(corner, yy, end, last, 0.08, 1.45, 0.095, "Under mask")
            stripe(
                end, last, end + direction * 10, last, 0.08, 1.45, 0.095, "Under mask"
            )
            if i % 2 == 0:
                disc(
                    end + direction * 10,
                    last,
                    0.148,
                    1.75,
                    0.15,
                    "Under mask",
                    0.06,
                    24,
                )
                disc(end + direction * 10, last, 0.24, 0.78, 0.115, "Oxide", 0.04, 20)

    if seed:
        for sign in (-1, 1):
            fan(-99, sign * 8, 1, sign, 9, 57, 16)
            fan(-112, sign * 14, -1, sign, 7, 27, 18)
            fan(68, sign * 10, 1, sign, 6, 23, 15)
    else:
        for sign in (-1, 1):
            fan(-32, sign * 7, 1, sign, 12, 69, 29)
            fan(-51, sign * 39, -1, sign, 9, 58, 31)
            fan(148, sign * 13, 1, sign, 7, 22, 22)
            fan(-210, sign * 5, 1, sign, 10, 30, 24)

            fan(-40, sign * 75, 1, sign, 6, 67, 21)
    usb(seed)
    mx, my, sx, sy = (37, 0, -79, 0) if seed else (-40, -5, 122, 24)
    for i in range(10):
        for j in range(10):
            disc(mx - 36 + i * 8, my - 36 + j * 8, 0.33, 2.2, 0.62, "Solder", 0.25, 12)
    chip(mx, my, 100, 100, 11, "STM32H750", "Cortex-M7")
    chip(sx, sy, 80, 119, 10, "SDRAM", "64 MB")
    for i in range(-6, 7):
        for sign in [-1, 1]:
            if not seed or abs(i) % 3 == 0:
                part(
                    mx + 7 * i,
                    my + sign * 57,
                    True,
                    "Ceramic" if i % 3 else "Epoxy",
                    0.73,
                )
    if seed:
        chip(-208, -21, 45, 45, 9, "TAC5242")
        for a in range(4):
            for j in range(6):
                x = -208 + (j - 2.5) * 6.6
                y = -21 + 24
                ang = a * pi / 2
                box(
                    -208 + (x + 208) * cos(ang) - (y + 21) * sin(ang),
                    -21 + (x + 208) * sin(ang) + (y + 21) * cos(ang),
                    1,
                    3,
                    4,
                    1.8,
                    "Solder",
                    0.56,
                    ang,
                )
        for x, y, v, s in [
            (-240, -42, 0, 0.94),
            (-237, 35, 0, 1.3),
            (-208, 37, 0, 1.58),
            (-184, 32, 1, 1.9),
            (-201, 19, 0, 0.8),
            (-222, 16, 1, 0.9),
            (-159, -40, 1, 1.7),
            (-148, -5, 1, 0.78),
            (-148, 7, 1, 0.78),
            (-174, 18, 1, 0.74),
        ]:
            part(x, y, v, "Ceramic", s)
        for x, y in [(-237, 35), (-159, -40), (-184, 32)]:
            outline(x, y, 21, 24)
        mark(-27, 0, 0.42, "Seed3", 12, angle=pi / 2)
        for x, y in [(-169, -15), (-175, 1), (-137, 33), (-161, 17), (-240, -23)]:
            part(x, y, False, "Epoxy", 0.73)
        for sign, name, led in [(1, "RESET", "PWR"), (-1, "BOOT", "USER")]:
            y = sign * 29
            box(111, y, 3, 35, 40, 6, "Epoxy", 1.8)
            box(111, y, 7, 31, 37, 3, "Aluminium", 0.88)
            for u in [-1, 1]:
                for v in [-1, 1]:
                    disc(111 + u * 12, y + v * 14, 9, 1.9, 1.5, "Oxide", 0.26)
            disc(111, y, 10, 13, 6, "Rubber")
            disc(111, y, 14, 12.3, 6, "Polymer", 1.8)
            mark(110, sign * 56, 0.45, name, 6.2)
            for xx in [135, 147, 160, 173, 186]:
                part(xx, sign * 51, True, "Epoxy" if xx % 2 else "Ceramic", 0.84)
            part(148, sign * 18, False, "Polymer", 1.06)
            mark(147, sign * 9, 0.45, led, 5.8)
        outline(169, 0, 27, 78)

    else:
        for x, y in [(-154, -119), (-174, 118), (207, 52)]:
            disc(x, y, 0.32, 8, 0.35, "Solder")
        for x, y, v in [
            (-235, -100, 1),
            (-235, 100, 1),
            (165, -100, 0),
            (235, -100, 0),
            (235, 100, 0),
        ]:
            outline(x, y, 32 if v else 68, 68 if v else 32, 2)
        for x, y, label in [
            (-235, -55, "C"),
            (-235, 55, "D"),
            (165, -72, "B"),
            (235, -72, "A"),
            (235, 72, "E"),
        ]:
            mark(x, y, 0.5, label, 9)
        outline(-253, 9, 31, 68)
        outline(-40, -5, 136, 134, 1.06)
        outline(122, 24, 102, 160, 1.13)
        outline(-145, -1, 41, 31, 1.45)
        for yy in [26, 48]:
            outline(-151, yy, 28, 16, 1)
        for xx, yy in [(-151, -36), (-176, 1), (-148, 67)]:
            part(xx, yy, xx == -176, "Epoxy", 1.28)
        box(-146, 0, 3, 33, 23, 6, "Aluminium", 2)
        box(-146, 0, 7, 29, 19, 4, "Polymer", 1.8)
        for y in [26, 48]:
            part(-151, y, False, "Ceramic", 1.94)
        for i in range(5):
            part(-126, 20 + i * 9, False, "Epoxy", 0.7)
        for j in [-1, 1]:
            for i in range(7):
                part(
                    122 + i * 9 - 27,
                    24 + j * 72,
                    True,
                    "Ceramic" if i % 3 else "Epoxy",
                    0.78,
                )
        for x, y in [(215, -22), (215, 22), (236, -36), (236, 36)]:
            box(x, y, 0.42, 15, 7, 0.65, "Solder", 0.3)
        for i in range(5):
            part(18, -30 + i * 14, False, "Ceramic", 0.86)
        for x, y in [(-222, -74), (-222, 126), (260, -112), (190, -112), (260, 88)]:
            disc(x, y, 10, 1.55, 0.25, "Silk")
        # Existing PC7 overlay is logical, not evidence of a physical header.
        mark(-40, -95, 0.4, "Seed2  DFM", 13.5)
        # Hidden underside packages are proxies only. No guessed silkscreen.
        box(
            -120,
            0,
            -22,
            63,
            91,
            12,
            "Epoxy",
            1.3,
            name="PCM3060 underside envelope • approximate",
        )
    box(
        40,
        0,
        -21,
        59,
        79,
        10,
        "Epoxy",
        1.4,
        name="QSPI underside envelope • approximate",
    )
