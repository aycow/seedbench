"""Verify the tracked source boundary and the reviewed visual assets, offline."""
# SPDX-License-Identifier: Apache-2.0
import hashlib
from pathlib import Path
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "assets/SHA256SUMS.txt"
ASSETS = ("assets/branding/", "docs/images/", "desktop/src-tauri/icons/")


def assets():
    return sorted(p.relative_to(ROOT).as_posix() for d in ASSETS
                  for p in (ROOT / d).rglob("*") if p.is_file())


def inventory():
    return "".join(hashlib.sha256((ROOT / n).read_bytes()).hexdigest() + "  " + n + "\n"
                   for n in assets())


def main():
    if sys.argv[1:] == ["--update-assets"]:
        MANIFEST.write_bytes(inventory().encode())
        return
    if sys.argv[1:]:
        raise SystemExit("Usage: python scripts/check_source.py [--update-assets]")
    if MANIFEST.read_bytes() != inventory().encode():
        raise SystemExit("Check artwork changes before running --update-assets.")
    if hashlib.sha256((ROOT / "LICENSE").read_bytes()).hexdigest() != (
        "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30"
    ):
        raise SystemExit("Check Apache-2.0 license bytes.")
    for directory in ("desktop-native", "timing", "desktop/src-tauri"):
        package = tomllib.loads((ROOT / directory / "Cargo.toml").read_text())["package"]
        if package["license"] != "Apache-2.0":
            raise SystemExit(f"Check {directory} package metadata.")
    for source, copy in (("seedbench.ico", "icon.ico"), ("seedbench-256.png", "icon.png")):
        if (ROOT / ASSETS[0] / source).read_bytes() != (ROOT / ASSETS[2] / copy).read_bytes():
            raise SystemExit("Refresh the optional desktop icon with python desktop/icon.py")
    print(f"Checked {len(assets())} visual assets, license and package metadata.")
    if (ROOT / ".git").exists():
        files = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT).decode().rstrip("\0").split("\0")
        if len(set(n.casefold() for n in files)) != len(files):
            raise SystemExit("Case-colliding source paths")
        missing = set(assets() + ["LICENSE", "NOTICE", "THIRD_PARTY_NOTICES.md",
                                  "assets/SHA256SUMS.txt", "README.md"]) - set(files)
        if missing:
            raise SystemExit(f"Missing tracked source inputs {sorted(missing)}")
        for n in files:
            p = ROOT / n
            if (p.is_symlink() or not p.resolve().is_relative_to(ROOT) or
                    n.startswith((".deps/", "out/")) or
                    p.suffix.lower() in {".zip", ".elf", ".exe", ".dll", ".bin", ".hex", ".iso", ".vdi"}):
                raise SystemExit(f"Review source boundary for {n}")
        print(f"Checked {len(files)} tracked paths.")


if __name__ == "__main__":
    main()
