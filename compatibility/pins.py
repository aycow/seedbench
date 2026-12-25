"""Record only the pinned upstream trees and initialized submodule revisions."""

import json
import subprocess

from build_external import verify
from catalog import LAB, REPOS, ROOT


def lock():
    pins = {}
    for name, (slug, revision) in REPOS.items():
        verify(name)
        modules = {}
        if (LAB / name / ".gitmodules").exists():
            rows = subprocess.check_output(
                ["git", "submodule", "status", "--recursive"], cwd=LAB / name, text=True
            )
            for row in rows.splitlines():
                if row.startswith("-"):
                    continue
                if not row.startswith(" "):
                    raise ValueError("Gitlink mismatch in " + name)
                sha, path, *_ = row.split()
                modules[path] = sha
        pins[name] = dict(
            repository="https://github.com/" + slug, revision=revision, modules=modules
        )
    return pins


if __name__ == "__main__":
    target = ROOT / "compatibility/pins.json"
    data = lock()
    if target.exists():
        assert data == json.loads(
            target.read_bytes()
        ), "upstream dependency tree changed"
    else:
        target.write_text(json.dumps(data, indent=2) + "\n")
    print(len(data), "verified trees")
