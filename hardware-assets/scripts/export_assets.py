"""Downsample Cycles masters in premultiplied alpha. Python 3.11+, Pillow."""

import hashlib
import io
import json
import math
from pathlib import Path

from layout import PORTS, SPECS, pads
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "out/m185/studio"
TARGET = ROOT / "desktop-native/assets/hardware"
EXTRA = {
    "shade": (100, 100, 128, 128),
    "emission": (60, 60, 128, 128),
    "azure": SPECS["cap"],
}
ALL = SPECS | EXTRA


def mask(kind, n):
    im = Image.new("RGBA", (n, n), "white")
    for y in range(n):
        for x in range(n):
            r = math.hypot(x + 0.5 - n / 2, y + 0.5 - n / 2) / (n / 2)
            v = (
                max(0, 1 - (r / 0.627) ** 4) ** 0.52
                * (0.64 + 0.36 * math.exp(-9 * r * r))
                if kind == "emission"
                else min(1, max(0, (1 - r) * 3.1)) ** 2
            )
            im.putpixel((x, y), (255, 255, 255, round(255 * v)))
    return im


def save():
    TARGET.mkdir(parents=True, exist_ok=True)
    assets = {}
    for key, (w, h, a, b) in ALL.items():
        if key in SPECS:
            with Image.open(SOURCE / (key + ".png")) as m:
                assert m.size == (a * 2, b * 2) and m.mode == "RGBA"
                im = (
                    m.convert("RGBa")
                    .resize((a, b), Image.Resampling.LANCZOS)
                    .convert("RGBA")
                )
        elif key == "azure":
            with Image.open(TARGET / "cap.webp") as im0:
                red, green, blue, alpha = im0.split()
                im = Image.merge(
                    "RGBA", (blue, Image.blend(red, green, 0.51), red, alpha)
                )
        else:
            im = mask(key, a)
        buf = io.BytesIO()
        im.save(buf, "PNG", optimize=True)
        f = TARGET / (key + ".webp")
        im.save(f, "WEBP", lossless=True, method=6)
        anchors = (
            [
                dict(
                    pad=p,
                    xy=[round(x, 3), round(y, 3)],
                    uv=[round(0.5 + x / w, 8), round(0.5 + y / h, 8)],
                )
                for p, x, y in pads(key == "seed3")
            ]
            if key.startswith("seed")
            else []
        )
        assets[key] = dict(
            world=[w, h],
            pixels=[a, b],
            pivot=[26 / 36 if key == "lug" else 0.5, 0.5],
            pads=anchors,
            bytes=f.stat().st_size,
            pngBytes=buf.tell(),
            rgba=a * b * 4,
            sha256=hashlib.sha256(f.read_bytes()).hexdigest(),
        )
    doc = dict(schema=1, assets=assets, terminals=PORTS)
    (TARGET / "manifest.json").write_text(
        json.dumps(doc, separators=(",", ":")) + "\n", encoding="utf8"
    )
    print(
        {k: sum(a[k] for a in assets.values()) for k in ["bytes", "pngBytes", "rgba"]}
    )


if __name__ == "__main__":
    save()
