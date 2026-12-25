"""Check the production files without Blender. Emit visual registration proofs."""

import hashlib
import json
import math
import shutil
import tempfile
from statistics import median
from pathlib import Path

from export_assets import ALL, PORTS, SOURCE, TARGET, pads
from PIL import Image, ImageDraw


def require(test, why):
    if not test:
        raise ValueError(why)


def check_surface(name, image):
    """Catch specific M18.4 defects even without the historical archive."""
    x, y = image.size
    if name == "lug":
        # The terminal pivot sits inside the drilled bore.
        cx, cy = round(x * 26 / 36), y // 2
        bore = image.getchannel("A").crop((cx - 3, cy - 3, cx + 3, cy + 3))
        require(bore.getextrema()[1] < 5, "blocked lug")
    elif name in ("cap", "azure", "push", "pot"):
        face = image.convert("L")
        cx, cy = x // 2, y // 2
        local = median(face.crop((cx - 5, cy - 5, cx + 5, cy + 5)).tobytes())
        center = face.crop((cx - 1, cy - 1, cx + 1, cy + 1))
        require(max(abs(v - local) for v in center.tobytes()) <= 10, "center pit")
    elif name == "lever-off":
        shaft = image.convert("L").crop(
            (int(x * .45), int(y * .59), int(x * .55), int(y * .74))
        )
        levels = sorted(shaft.tobytes())
        # Allow for Cycles noise while rejecting a nearly flat shaft.
        spread = levels[int(0.9 * len(levels))] - levels[len(levels) // 10]
        require(spread > 40, "flat shaft")


def validate(root=TARGET, output=None):
    doc = json.loads((root / "manifest.json").read_bytes())
    require(doc.get("schema") == 1 and doc.get("terminals") == PORTS, "manifest")
    art = doc["assets"]
    require(
        set(art) == set(ALL) == {p.stem for p in root.glob("*.webp")},
        "missing or extra layers",
    )
    for name, (w, h, x, y) in ALL.items():
        a = art[name]
        require(
            a["world"] == [w, h]
            and a["pixels"] == [x, y]
            and max(x, y) <= 2048
            and a["rgba"] == 4 * x * y,
            "dimensions",
        )
        require(
            a["pivot"] == ([26 / 36, 0.5] if name == "lug" else [0.5, 0.5]), "pivot"
        )
        f = root / (name + ".webp")
        require(
            f.stat().st_size == a["bytes"]
            and hashlib.sha256(f.read_bytes()).hexdigest() == a["sha256"],
            "file integrity",
        )
        with Image.open(f) as image:
            require(image.mode == "RGBA" and image.size == (x, y), "texture")
            alpha = image.getchannel("A")
            left, t, r, b = alpha.getbbox()
            require(
                min(left, t, x - r, y - b) > 0
                and alpha.getextrema() == (0, 255)
                and sum(alpha.histogram()[1:255]) > 10,
                "alpha",
            )
            check_surface(name, image)
            if not name.startswith("seed"):
                continue
            seed = name == "seed3"
            pins = a["pads"]
            require(len(pins) == (41 if seed else 51), "pin count")
            overlay = image.copy()
            pen = ImageDraw.Draw(overlay)
            for p, (label, dx, dy) in zip(pins, pads(seed)):
                require(
                    p["pad"] == label and math.dist(p["xy"], [dx, dy]) < 0.0001,
                    "pin order/position",
                )
                u, v = p["uv"]
                require(
                    math.dist([(u - 0.5) * w, (v - 0.5) * h], [dx, dy]) < 0.0001,
                    "projection",
                )
                px, py = round(x * u), round(y * v)

                def gold(i, j):
                    red, g, blue, opacity = image.getpixel((i, j))
                    return red > 130 and red - blue > 55 and opacity >= 245

                if label != "LED":
                    if seed:
                        require(alpha.getpixel((px, py)) < 4, "blocked through hole")
                        require(
                            all(
                                gold(px + i, py + j)
                                for i, j in [(16, 0), (-16, 0), (0, 16), (0, -16)]
                            ),
                            "ring",
                        )
                    else:
                        require(gold(px, py), "header center")
                color = "#63ffd1" if label != "LED" else "#ff70a4"
                pen.ellipse((px - 9, py - 9, px + 9, py + 9), outline=color, width=2)
                pen.line((px - 5, py, px + 5, py), color, 1)
                pen.line((px, py - 5, px, py + 5), color, 1)
                pen.text(
                    (px, py + (-15 if dy < 0 else 15)),
                    label,
                    fill=color,
                    anchor="mm",
                    stroke_width=1,
                    stroke_fill="black",
                )
            require(
                alpha.getpixel((x - 30, y // 2)) > 240
                and alpha.getpixel((x - 30, y // 2 + 115)) < 10,
                "USB right",
            )
            if output:
                output.mkdir(exist_ok=True, parents=True)
                overlay.save(output / (name + "-anchors.png"))
    require(
        sum(a["rgba"] for a in art.values()) < 32 * 2**20
        and sum(a["bytes"] for a in art.values()) < 10**7,
        "budget",
    )


def negatives():
    with tempfile.TemporaryDirectory() as td:
        target = Path(td) / "bad"
        shutil.copytree(TARGET, target)
        manifest = target / "manifest.json"
        cases = {"blocked lug": "lug", "center pit": "cap", "flat shaft": "lever-off"}
        for defect in ("schema", "pixels", "anchor", "pivot", *cases, "corrupt", "missing"):
            if defect in cases:
                # Exercise the specific detector independently of file integrity.
                name = cases[defect]
                with Image.open(TARGET / (name + ".webp")) as image:
                    x, y = image.size
                    if name == "lug":
                        image.putpixel((round(x * 26 / 36), y // 2), (0, 0, 0, 255))
                    elif name == "cap":
                        image.putpixel((x // 2, y // 2), (255, 255, 255, 255))
                    else:
                        image.paste((72, 72, 72, 255), (0, y // 2, x, y))
                    try:
                        check_surface(name, image)
                    except ValueError as error:
                        if str(error) == defect:
                            continue
                        raise
                    raise AssertionError("accepted " + defect)
            obj = json.loads((TARGET / "manifest.json").read_bytes())
            a = obj["assets"]["seed3"]
            if defect == "schema":
                obj["schema"] = 0
            if defect == "pixels":
                a["pixels"][0] = 4096
            if defect == "anchor":
                a["pads"][0]["uv"][0] += 0.01
            if defect == "pivot":
                obj["assets"]["lug"]["pivot"][0] = 0.5
            if defect == "corrupt":
                (target / "pot.webp").write_bytes(b"bad")
            if defect == "missing":
                (target / "pot.webp").unlink()
            manifest.write_text(json.dumps(obj))
            try:
                validate(target)
            except ValueError:
                continue
            raise AssertionError("accepted " + defect)


if __name__ == "__main__":
    validate(output=SOURCE.parent / "diagnostics")
    negatives()
    print(
        "PASS 18 layers, every contact + PC7, alpha, USB orientation, pivots, budgets, surfaces and 9 negative tests"
    )
