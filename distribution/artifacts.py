import sys, os, json, hashlib, time, subprocess as sp, csv, zipfile, platform, shutil, tempfile
from pathlib import Path
from collections import defaultdict
from datetime import datetime, timezone


def portable(c):
    paths = c.files(c.PAYLOAD)
    mapping = json.loads((c.WORK / "managed.json").read_bytes())

    def group(f):
        path = f.relative_to(c.PAYLOAD)
        if f.name == "vcruntime140.dll":
            return "CPython"
        if f.name == "SeedBench.exe":
            return "Native"
        if "licenses" in path.parts or f.suffix == ".md" or "NOTICES" in f.name:
            return "Notices and docs"
        if path.parts[0] == "resources":
            return "Examples"
        if path.parts[0] != "runtime":
            return "Manifest"
        if path.parts[1] == "SeedTiming.exe":
            return "Timing"
        if path.parts[1] == "vendor":
            return path.parts[2]
        if path.parts[1] == "renode":
            if (
                mapping.get(f.name, "").startswith("runtimepack.")
                or "host" in path.parts
            ):
                return ".NET and Windows SDK"
            if f.name.endswith(".so"):
                return "Renode native"
            return "Renode"
        return {"python": "CPython", "binutils": "Binutils"}.get(
            path.parts[1], "Backend and models"
        )

    details = []
    with zipfile.ZipFile(c.ZIP, "w", zipfile.ZIP_DEFLATED, compresslevel=7) as z:
        for f in paths:
            name = f.relative_to(c.PAYLOAD).as_posix()
            raw = f.read_bytes()
            if str(Path.home()).encode().lower() in raw.lower():
                raise RuntimeError(name)
            info = zipfile.ZipInfo("SeedBench/" + name, (2026, 1, 1, 0, 0, 0))
            z.writestr(info, raw, zipfile.ZIP_DEFLATED, compresslevel=7)
            details.append(
                dict(
                    file=name,
                    group=group(f),
                    bytes=len(raw),
                    compressed=info.compress_size,
                    sha256=hashlib.sha256(raw).hexdigest(),
                )
            )
    totals = defaultdict(lambda: dict(bytes=0, compressed=0, files=0))
    for d in details:
        item = totals[d["group"]]
        for key in ["bytes", "compressed"]:
            item[key] += d[key]
        item["files"] += 1
    print(dict(totals))
    with (c.OUT / "M24-package-size.csv").open("w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(details[0]))
        w.writeheader()
        w.writerows(details)
    parts = json.loads((c.WORK / "components.json").read_bytes())
    for r in parts:
        groups = {
            "First party": ["Native", "Backend and models", "Examples", "Timing"],
            "Rust": ["Native", "Timing"],
            "capstone": ["capstone"],
            "Examples": ["Examples"],
            "Renode": ["Renode", "Renode native"],
            "Framework": [".NET and Windows SDK"],
            "Python": ["CPython"],
            "Binutils": ["Binutils"],
        }
        if "rustTargets" in r:
            groups["Rust"] = r["rustTargets"]
        selected = [d for d in details if d["group"] in groups.get(r["group"], [])]
        r["sizeScope"] = "shared component group, non-additive"
        if r.get("files"):
            selected = [
                d
                for d in details
                if d["file"].startswith("runtime/renode/")
                and Path(d["file"]).name in r["files"]
            ]
            r["sizeScope"] = "managed graph file match by basename, non-additive"
        if r["group"] == "Installer":
            r["sizeScope"] = "installer only, included in solid archive"
        if not r["portable"] and not r["installer"]:
            selected = []
        r["requiredGroups"] = groups.get(r["group"], [])
        r["bytes"] = sum(f["bytes"] for f in selected)
        r["compressed"] = sum(f["compressed"] for f in selected)
    c.write(
        c.OUT / "M24-runtime-inventory.json",
        dict(groups=totals, files=details, components=parts),
    )


def installer(c):
    import bootstrap
    core, helper = bootstrap.prepare(c)
    version = os.environ.get("DAISY_SETUP_VERSION", c.VERSION)
    if version != "0.1.0-alpha.2" and (
        not all(n.isdecimal() for n in version.split("."))
        or len(version.split(".")) != 3
    ):
        raise ValueError(version)
    dest = c.SETUP if version == c.VERSION else c.WORK / "upgrade-fixture.exe"
    source = (c.DIST / "setup.nsi").read_text(encoding="utf-8-sig")
    paths = c.files(c.PAYLOAD)
    names = sorted([p.name for p in c.PAYLOAD.iterdir()] + ["Uninstall.exe"])

    def move(a, b, n):
        return f'  Rename "$INSTDIR\\{a}{n}" "$INSTDIR\\{b}{n}"'

    backup = "\n".join(
        f'  IfFileExists "$INSTDIR\\{n}" 0 +3\n'
        + move("", ".previous\\", n)
        + "\n  IfErrors restore"
        for n in names
    )
    restore = "\n".join(move(".previous\\", "", n) for n in names)
    commit = "\n".join(
        move(".incoming\\", "", n) + "\n  IfErrors rollback" for n in names
    )
    rollback = "\n".join(move("", ".incoming\\", n) for n in names)
    dirs = sorted(
        (p for p in c.PAYLOAD.rglob("*") if p.is_dir()), key=lambda p: -len(p.parts)
    )
    delete = "\n".join(
        [f'  Delete "$\u007bfolder\u007d\\{p.relative_to(c.PAYLOAD)}"' for p in paths]
        + ['  Delete "$\u007bfolder\u007d\\Uninstall.exe"']
        + [f'  RMDir "$\u007bfolder\u007d\\{p.relative_to(c.PAYLOAD)}"' for p in dirs]
    )
    # Check each owned file after deletion. Do not mistake an unrelated
    # file in a retained non-empty directory for an uninstall failure.
    removal = "\n".join(
        f'  Delete "$INSTDIR\\{p.relative_to(c.PAYLOAD)}"\n'
        f'  IfFileExists "$INSTDIR\\{p.relative_to(c.PAYLOAD)}" removalFailed'
        for p in paths
    )
    removal += "\n" + "\n".join(
        f'  RMDir "$INSTDIR\\{p.relative_to(c.PAYLOAD)}"' for p in dirs
    )
    minimum_mib = max(500, (sum(f.stat().st_size for f in paths) + 2**20 - 1) // 2**20 + 32)
    for key, text in dict(
        VERSION=version,
        TUPLE="0.1.0.2" if version == "0.1.0-alpha.2" else version + ".0",
        PAYLOAD=str(core),
        HELPER=str(helper),
        TERMS=str(c.DIST / "notices/upstream.txt"),
        OUTPUT=str(dest),
        MINMIB=str(minimum_mib),
        MINBYTES=str(minimum_mib * 2**20),
        KIB=str(sum(f.stat().st_size for f in paths) // 1024),
        DELETE=delete,
        REMOVE=removal,
        PLAN=c.digest(c.WORK / "plan.tsv"),
        BACKUP=backup,
        RESTORE=restore,
        COMMIT=commit,
        ROLLBACK=rollback,
    ).items():
        source = source.replace("@" + key + "@", text)
    source = source.replace(
        "..\\desktop\\src-tauri\\icons\\icon.ico",
        str(c.ROOT / "desktop/src-tauri/icons/icon.ico"),
    )
    target = c.WORK / "setup.nsi"
    target.write_text(source, encoding="utf-8-sig")
    # Use a fresh verified tool tree even when packaging from an older cache.
    release = "nsis-3.13"
    archive = c.CACHE / (release + ".zip")
    pins = json.loads((c.DIST / "pins.json").read_bytes())
    if c.digest(archive) != pins[archive.name]["sha256"]:
        raise ValueError("Unexpected NSIS compiler package. Run package.py prepare.")
    with tempfile.TemporaryDirectory(dir=c.CACHE) as tmp, zipfile.ZipFile(archive) as z:
        z.extractall(tmp)
        compiler = Path(tmp) / release / "Bin/makensis.exe"
        env = {k: v for k, v in os.environ.items() if k.upper() not in ("NSISDIR", "NSISCONFDIR")}
        sp.run([compiler, "/V3", "/NOCONFIG", target], env=env, check=True)


def verify(c):
    """Check both sides of the acquisition boundary without running setup."""
    import re

    plan = [line.split("\t") for line in (c.WORK / "plan.tsv").read_text().splitlines()]
    owned = {r[2]: r[4] for r in plan if r[0] == "core"}
    manifest = {r[2]: r[4] for r in plan if r[0] != "archive"}
    if manifest != {p.relative_to(c.PAYLOAD).as_posix(): c.digest(p) for p in c.files(c.PAYLOAD)}:
        raise ValueError("Reconstructed payload differs from the plan")
    tool = shutil.which("7z") or r"C:\Program Files\7-Zip\7z.exe"
    listing = sp.check_output([tool, "l", "-ba", "-slt", "-sccUTF-8", c.SETUP]).decode()
    items = re.findall(r"(?m)^Path = (.+?)\r?\nSize = (\d*)\r?$", listing)
    checked, extras = {}, {}
    with zipfile.ZipFile(c.CACHE / "nsis-3.13.zip") as z:
        expected = {Path(f).name: z.read(f) for f in z.namelist()
                    if f.endswith(("x86-unicode/nsDialogs.dll", "x86-unicode/System.dll", "/Wizard/win.bmp"))}
    expected["modern-wizard.bmp"] = expected.pop("win.bmp")
    expected["Acquire.exe"] = (c.WORK / "Acquire.exe").read_bytes()
    expected["SeedBench-terms.txt"] = (c.DIST / "notices/upstream.txt").read_bytes()
    with sp.Popen([tool, "x", "-so", c.SETUP], stdout=sp.PIPE) as proc:
        try:
            for name, length in items:
                size = int(length) if length else len(expected[Path(name).name])
                data = proc.stdout.read(size)
                digest = hashlib.sha256(data).hexdigest()
                if name.startswith("$PLUGINSDIR\\"):
                    if expected[Path(name).name] != data:
                        raise ValueError(name)
                    extras[Path(name).name] = dict(bytes=size, sha256=digest)
                else:
                    rel = Path(name).relative_to(".incoming").as_posix()
                    if rel in checked or owned.get(rel) != digest:
                        raise ValueError(name)
                    checked[rel] = digest
            if proc.stdout.read(1) or proc.wait(timeout=60) or checked != owned or extras.keys() != expected.keys():
                raise ValueError("Installer content mismatch")
        finally:
            if proc.poll() is None:
                proc.kill()
    report = dict(installer=c.digest(c.SETUP), version=c.VERSION, core=checked, helperAndPlugins=extras,
                  plan=c.digest(c.WORK / "plan.tsv"), installedFiles=len(manifest),
                  installedBytes=sum(int(r[3]) for r in plan if r[0] != "archive"))
    c.write(c.OUT / "verified.json", report)
    print("Verified", len(checked), "embedded files and", len(extras), "setup resources.")
