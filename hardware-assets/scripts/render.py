"""Run with Blender's --background --factory-startup."""

import json
import sys
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from controls import BUILD
from layout import SPECS, pads
from studio import setup

folder, samples, cpu, scale, *keys = sys.argv[sys.argv.index("--") + 1 :]
folder = Path(folder)
scale = int(scale)
for key in keys:
    w, h, rx, ry = SPECS[key]
    board = key.startswith("seed")
    backend = setup(
        w, h, (scale * rx, scale * ry), 0.1 if board else 0.2, int(samples), int(cpu)
    )
    if board:
        from boards import assemble

        assemble(key == "seed3")
    else:
        BUILD[key]()
    s = bpy.context.scene
    s.render.filepath = "//" + key + ".png"
    bpy.ops.wm.save_as_mainfile(filepath=str(folder / (key + ".blend")), compress=True)
    s.render.filepath = str(folder / (key + ".png"))
    bpy.ops.render.render(write_still=True)
    (folder / (key + ".json")).write_text(
        json.dumps(
            dict(
                version=bpy.app.version_string,
                engine="Cycles",
                backend=backend,
                seed=s.cycles.seed,
                view=s.view_settings.view_transform,
                samples=s.cycles.samples,
                master=[scale * rx, scale * ry],
                objects=len(s.objects),
                anchors=list(pads(key == "seed3")) if board else [],
            ),
            indent=2,
        )
    )

if set(keys) == set(SPECS):
    from swatches import library

    library(folder)
