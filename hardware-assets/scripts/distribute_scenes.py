"""Prepare local release copies. Python 3.14+ for Blender's Zstandard stream."""

import re
from pathlib import Path
from shutil import copyfile

from compression import zstd
from export_assets import SOURCE
from layout import SPECS


def prepare(dest: Path):
    dest.mkdir(parents=True, exist_ok=True)
    for key in [*SPECS, "studio"]:
        f = SOURCE / (key + ".blend")
        data = zstd.decompress(f.read_bytes())
        if not data.startswith(b"BLENDER-v405"):
            raise ValueError(
                "Review metadata policy before using a different Blender version"
            )

        # Blender 4.5's factory File Browser remembers the Documents directory
        # even for a self-contained background save. Clear this UI field only.
        # Keep string capacity, offsets, packed data and every other field intact.
        def relative(match):
            return b"//".ljust(len(match[0]), b"\x00")

        data = re.sub(
            rb"(?<=\x00)[A-Z]:\\Users\\[^\\\x00]+\\Documents(?=\x00)",
            relative,
            data,
            flags=re.I,
        )
        if re.search(rb"(?i)([A-Z]:[\\/]users[\\/]|/home/|/Users/)", data):
            raise ValueError("Check remaining local paths in " + f.name)
        (dest / f.name).write_bytes(data)
        if key in SPECS:
            copyfile(f.with_suffix(".json"), dest / (key + ".json"))


if __name__ == "__main__":
    prepare(SOURCE.parent / "editable")
