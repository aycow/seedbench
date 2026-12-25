"""Editable material library and studio rig for File > Append."""

import sys
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from studio import M, lathe, mark, setup


def library(folder):
    setup(350, 250, (1400, 1000), 0.2, 20, True)
    for i, name in enumerate(M):
        x, y = (i % 5 - 2) * 67, (i // 5 - 2) * 48 - 4
        lathe(
            x,
            y,
            [
                (17, 0),
                (17, 6),
                (16, 9),
                (14, 11),
                (11, 13),
                (6, 14),
                (0.2, 15),
                (0.01, 15),
                (0.01, 0),
            ],
            name,
            96,
            name="Sample • " + name,
        )
        mark(x, y + 21, 1, name, 4.4)
    bpy.context.scene.render.filepath = "//studio.png"
    bpy.ops.wm.save_as_mainfile(filepath=str(folder / "studio.blend"), compress=True)


if __name__ == "__main__":
    library(Path(sys.argv[sys.argv.index("--") + 1]).resolve())
