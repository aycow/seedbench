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
            return "App-local CRT"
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
            "Python": ["CPython", "App-local CRT"],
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
    version = os.environ.get("DAISY_SETUP_VERSION", c.VERSION)
    if version != "0.1.0-alpha.1" and (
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
    minimum_mib = max(350, (sum(f.stat().st_size for f in paths) + 2**20 - 1) // 2**20 + 32)
    for key, text in dict(
        VERSION=version,
        TUPLE="0.1.0.1" if version == "0.1.0-alpha.1" else version + ".0",
        PAYLOAD=str(c.PAYLOAD),
        OUTPUT=str(dest),
        MINMIB=str(minimum_mib),
        MINBYTES=str(minimum_mib * 2**20),
        KIB=str(sum(f.stat().st_size for f in paths) // 1024),
        DELETE=delete,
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
    report = json.loads((c.OUT / "M24-runtime-inventory.json").read_bytes())
    manifest = {r["file"]: r["sha256"] for r in report["files"]}
    with tempfile.TemporaryDirectory() as tmp, zipfile.ZipFile(c.ZIP) as z:
        assert sorted(z.namelist()) == sorted(
            "SeedBench/" + name for name in manifest
        )
        z.extractall(tmp)
        for name, digest in manifest.items():
            assert (
                c.digest(Path(tmp) / "SeedBench" / name)
                == digest
                == c.digest(c.PAYLOAD / name)
            ), name
    assert c.SETUP.read_bytes()[:2] == b"MZ"
    source = hashlib.sha256()
    for (
        directory
    ) in "scripts distribution desktop-native/src hardware audio live peripherals platforms profiling timing/src timing/profiles".split():
        for f in c.files(c.ROOT / directory):
            if f.suffix in (
                ".py",
                ".rs",
                ".nsi",
                ".cs",
                ".repl",
                ".resc",
                ".json",
                ".rc",
            ):
                source.update(
                    f.relative_to(c.ROOT).as_posix().encode() + f.read_bytes()
                )
    for rel in ("timing/session.py", "timing/acquire.py", "timing/pack.py",
                "timing/Recorder.cs", "timing/ConditionProbe.cs",
                "timing/Cargo.toml", "desktop-native/Cargo.toml", "desktop-native/build.rs"):
        source.update(rel.encode() + (c.ROOT / rel).read_bytes())
    now = datetime.now(timezone.utc).isoformat()
    record = dict(
        sourceTree=source.hexdigest(),
        armGNU="10-2020-q4-major",
        libDaisy=c.REV,
        pins=json.loads((c.DIST / "pins.json").read_bytes()),
        cargoLock=c.digest(c.ROOT / "desktop-native/Cargo.lock"),
        timingLock=c.digest(c.ROOT / "timing/Cargo.lock"),
        embedded=json.loads((c.PAYLOAD / "version.json").read_bytes()),
        timestamp=now,
        version=c.VERSION,
        OS=platform.platform(),
        python=platform.python_version(),
        rust=sp.check_output(["rustc", "-V"], text=True).strip(),
        config="locked release MSVC, remapped user profile, RC, ZIP deflate 7, NSIS 3.13 solid zlib",
        installer=c.SETUP.stat().st_size,
        zip=c.ZIP.stat().st_size,
        installed=sum(r["bytes"] for r in report["files"]),
        artifacts={f.name: c.digest(f) for f in [c.SETUP, c.ZIP]},
    )
    c.write(c.RELEASE / "build.json", record)
    sums = "".join(
        c.digest(f) + "  " + f.name + "\n"
        for f in c.files(c.RELEASE)
        if f.name != "SHA256SUMS.txt"
    )
    (c.RELEASE / "SHA256SUMS.txt").write_text(sums)
    for f in [c.SETUP, c.ZIP]:
        c.put(f, c.OUT / f.name)
        assert c.digest(c.OUT / f.name) == record["artifacts"][f.name]
    print("Verified both artifacts", record["artifacts"])
