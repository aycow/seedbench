"""Blender-only audit of saved scenes and fresh builds, no renderer needed."""

import json
import sys
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from boards import assemble
from controls import BUILD
from layout import SPECS
from studio import setup

if __name__ == "__main__":
    root = Path(sys.argv[sys.argv.index("--") + 1])
    for key, (w, h, x, y) in SPECS.items():
        f = root / (key + ".blend")
        settings = json.loads(f.with_suffix(".json").read_bytes())
        bpy.ops.wm.open_mainfile(
            filepath=str(f.resolve()), load_ui=False, use_scripts=False
        )
        s = bpy.context.scene
        assert s.camera.data.type == "ORTHO" and s.render.engine == "CYCLES"
        assert abs(s.camera.data.ortho_scale - max(w, h)) < 0.0001
        assert (s.render.resolution_x, s.render.resolution_y) == (x * 2, y * 2)
        assert s.render.film_transparent and s.render.filepath == "//" + key + ".png"
        assert len(bpy.data.lights) == 5

        def materials():
            return {
                a.name
                for o in bpy.context.scene.objects
                if o.type in ("MESH", "FONT")
                for a in o.data.materials
            }

        used = materials()
        assert used
        assert not bpy.data.libraries and not [a for a in bpy.data.images if a.filepath]
        assert len(s.objects) == settings["objects"]
        counts = sorted(
            (o.type, len(o.data.vertices) if o.type == "MESH" else 0) for o in s.objects
        )
        is_board = key.startswith("seed")
        setup(w, h, (x * 2, y * 2), 0.1 if is_board else 0.2, 20, True)
        if is_board:
            assemble(key == "seed3")
        else:
            BUILD[key]()
        assert used == materials()
        assert counts == sorted(
            (o.type, len(o.data.vertices) if o.type == "MESH" else 0)
            for o in bpy.context.scene.objects
        )
        print("PASS", key, len(counts), flush=True)
