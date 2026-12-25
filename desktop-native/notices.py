"""Inventory crates and bundled font notices after building the native Windows preview."""
import hashlib
import json
from pathlib import Path
import subprocess

base = Path(__file__).resolve().parent
out = base.parent/"out"
out.mkdir(exist_ok=True)
packages = json.loads(subprocess.check_output([
    "cargo","metadata","--locked","--offline","--format-version","1",
    "--filter-platform","x86_64-pc-windows-msvc"], cwd=base))["packages"]
texts = {}
labels = []
for package in packages:
    if not package["source"]:
        continue
    folder = Path(package["manifest_path"]).parent
    names = [p for p in folder.iterdir() if p.is_file() and
             p.name.lower().startswith(("license","licence","copying","copyright","notice"))]
    name,version = package["name"],package["version"]
    if name=="epaint_default_fonts":
        names.extend(folder.rglob("*.txt"))
    refs = []
    for path in sorted(set(names)):
        text = path.read_text(encoding="utf-8-sig", errors="replace").strip()
        key = hashlib.sha256(text.encode()).hexdigest()[:12]
        texts[key] = text
        refs.append(f"{path.name} [{key}]")
    labels.append(f"{name} {version} · {package['license']} · https://crates.io/crates/{name}/{version} · "
                  + (", ".join(refs) if refs else "Check upstream notices"))
with (out/"Native-Notices.txt").open("w", encoding="utf8") as target:
    print("SeedBench native dependency inventory · Windows x64", file=target)
    print("Includes build and optional dependencies. Review missing notices before redistribution.", file=target)
    for item in labels:
        print(item,file=target)
    for key,text in texts.items():
        print(f"\n--- [{key}] ---\n{text}",file=target)
print(len(labels),"packages,",len(texts),"unique notice texts")
