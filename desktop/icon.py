"""Refresh the optional desktop's local copies of the SeedBench icon."""
from pathlib import Path
from shutil import copyfile


if __name__ == "__main__":
    desktop = Path(__file__).resolve().parent
    artwork = desktop.parent / "assets/branding"
    out = desktop / "src-tauri/icons"
    out.mkdir(parents=True, exist_ok=True)
    copyfile(artwork / "seedbench.ico", out / "icon.ico")
    copyfile(artwork / "seedbench-256.png", out / "icon.png")
