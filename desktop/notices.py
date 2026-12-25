"""Assemble attribution for the local Windows companion executable after a locked build."""
from pathlib import Path
import hashlib
import json
import subprocess
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parent
OUT = ROOT.parent/"out"
OUT.mkdir(exist_ok=True)
licenses = {}
items = []


def notice(label, text):
    key = hashlib.sha256(text.strip().encode()).hexdigest()[:12]
    licenses[key] = text.strip()
    items.append(f"{label} [{key}]")


def files(path):
    for file in sorted(path.iterdir()):
        if file.is_file() and file.name.lower().startswith(("license", "licence", "copying", "notice")):
            yield file


def extra(package):
    if package["name"].startswith("webview2-com"):
        source = "wravery/webview2-rs/edc2caf886175ccaebe86078c9cfe1ae2a187328"
    elif package["name"] == "alloc-stdlib":
        source = "dropbox/rust-alloc-no-stdlib/0a81fd6928ea3b33c8cd484aa4575d50ffb98012"
    elif package["name"] == "tauri-plugin":
        return (ROOT/"node_modules/@tauri-apps/api/LICENSE-APACHE-2.0").read_text(encoding="utf8")
    elif package["name"] == "selectors":
        return mpl.read_text(encoding="utf8")
    else:
        raise ValueError(package["name"])
    with urllib.request.urlopen(f"https://raw.githubusercontent.com/{source}/LICENSE", timeout=30) as f:
        return f.read().decode()


for directory, pkg in json.loads((ROOT/"package-lock.json").read_text())["packages"].items():
    if not directory or pkg.get("dev"):
        continue
    texts = list(files(ROOT/directory))
    if directory.endswith("plugin-dialog"):
        texts.append(ROOT/"node_modules/@tauri-apps/api/LICENSE-APACHE-2.0")
    if not texts:
        raise ValueError(directory)
    for file in texts:
        notice(f"{directory[13:]} {pkg['version']} · {pkg['license']}", file.read_text(encoding="utf8"))

metadata = subprocess.check_output(["cargo","metadata","--format-version","1","--locked","--offline",
                                    "--filter-platform","x86_64-pc-windows-msvc"],cwd=ROOT/"src-tauri")
packages = json.loads(metadata)["packages"]
mpl = next(file for p in packages if p["license"]=="MPL-2.0" for file in files(Path(p["manifest_path"]).parent))
for pkg in packages:
    if not pkg["source"]:
        continue
    name = pkg["name"]
    label = f"{name} {pkg['version']} · {pkg['license']} · https://crates.io/crates/{name}/{pkg['version']}"
    texts = list(files(Path(pkg["manifest_path"]).parent))
    if not texts:
        notice(label, extra(pkg))
    for file in texts:
        notice(label,file.read_text(encoding="utf8"))

version = "1.0.3800.47"
nupkg = ROOT.parent/".deps/webview.nupkg"
if not nupkg.exists():
    pkg = "microsoft.web.webview2"
    urllib.request.urlretrieve(f"https://api.nuget.org/v3-flatcontainer/{pkg}/{version}/{pkg}.{version}.nupkg", nupkg)
with zipfile.ZipFile(nupkg) as z:
    for file in ["LICENSE.txt", "NOTICE.txt"]:
        notice("Microsoft WebView2 SDK "+version, z.read(file).decode("utf-8-sig"))

with (OUT/"Desktop-Notices.txt").open("w",encoding="utf8") as out:
    print("SeedBench desktop dependency notices\n",file=out)
    print("Includes build dependencies. Unmodified MPL crate sources are available at the corresponding crate links.",file=out)
    for line in items:
        print(line,file=out)
    for key, text in licenses.items():
        print(f"\n--- [{key}] ---\n{text}",file=out)
print(len(items),"records",len(licenses),"distinct texts")
