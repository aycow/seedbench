"""Build-time inventories only. SPDX packages describe direct and transitive inputs."""

import configparser
import zipfile
from pathlib import Path
from datetime import datetime, timezone
import hashlib, json, re, sys, subprocess as sp


def check_demos(c):
    """Reject historical demo builds that link the ST USB middleware."""
    results = []
    target = c.PAYLOAD / "resources/examples"
    if {p.stem for p in target.glob("*.elf")} != set(c.EXAMPLES):
        raise ValueError("Unreviewed or missing example")
    for name in c.EXAMPLES:
        _, base = c.paths(name)
        metadata = json.loads(base.with_suffix(".json").read_bytes())
        link = base.with_suffix(".map")
        if c.digest(link) != metadata["map_sha256"]:
            raise ValueError("Rebuild stale map for " + name)
        live = link.read_text(errors="replace").partition("Linker script and memory map")[2]
        live = live.partition("Cross Reference Table")[0]
        if "libdaisy.a(" not in live or "Default_Handler" not in live:
            raise ValueError("Unrecognized GNU map for " + name)
        objects = sorted(set(re.findall(r"libdaisy\.a\(([^)]+)\)", live)))
        elf = target / (name + ".elf")
        if (any("usb" in obj.lower() for obj in objects)
                or re.search(rb"USB[DH]_|h[ph]cd_USB_OTG", elf.read_bytes())):
            raise ValueError("USB objects in " + name + ". Rebuild demos with M24_NO_USB=1")
        results.append(dict(name=name, elf=c.digest(elf), map=metadata["map_sha256"],
                            libDaisyObjects=objects))
    c.write(c.WORK / "demo-links.json", results)


def audit(c):
    check_demos(c)
    root, p, cache = c.ROOT, c.PAYLOAD, c.CACHE
    licenses = p / "licenses"
    licenses.mkdir(exist_ok=True)
    ren = p / "runtime/renode"
    notices = ren / "licenses"
    upstream = "https://github.com/renode/renode/releases/tag/v1.17.1"
    data = []
    extra = json.loads((c.DIST / "notices.json").read_bytes())

    evidence = json.loads((c.DIST / "nuget-evidence.json").read_bytes())
    packs = json.loads((c.DIST / "m24-frameworks.json").read_bytes())
    reviewed = {
        "CMSIS-DSP": "Apache-2.0", "CMSIS_5": "Apache-2.0", "STM32H7xx": "Apache-2.0",
        "STM32H7xx_HAL_Driver": "BSD-3-Clause", "libllvm-disas": "Apache-2.0",
        "PacketDotNet": "LGPL-3.0-or-later", "K4os.Compression.LZ4": "BSD-2-Clause", "BitMiracle.LibJpeg.NET": "BSD-3-Clause",
        "BigGustave": "Unlicense", "crypto": "MIT", "libtftp": "BSD-3-Clause",
        "libtftp.Reference": "BSD-3-Clause",
        "runtimepack.Microsoft.NETCore.App.Runtime.win-x64": "MIT",
    }
    for plugin in ("CoSimulationPlugin", "SampleCommandPlugin", "SystemCPlugin", "TracePlugin", "WiresharkPlugin"):
        reviewed[plugin] = "MIT"

    def entry(name, version, license, url, group, text, role, portable=True):
        proof = evidence.get(name + "/" + version)
        if proof:
            dll = ren / Path(proof["member"]).name
            if c.digest(dll) != proof["dllSHA256"]:
                raise ValueError("NuGet payload changed " + name)
            license = proof["expression"] or license
        license = reviewed.get(name, license)
        if name in ("gpu-alloc", "gpu-descriptor", "gpu-alloc-types", "gpu-descriptor-types"):
            base = f"m201-{name}-{version}"
            text = ", ".join(retain(cache / (base + suffix), "additional/" + base + suffix)
                             for suffix in (".txt", "-MIT.txt", "-APACHE.txt"))
        if name == "hexf-parse":
            text = retain(cache / "m201-cc0.txt", "additional/CC0.txt")
        if name.startswith("GirCore."):
            text = retain(cache / "m201-gir.txt", "additional/GirCore.txt")
        if name == "NaCl.Net":
            text = retain(cache / "m201-nacl.txt", "additional/NaCl.txt")
        if name == "runtime.win-x64.runtime.native.System.Data.SqlClient.sni":
            with zipfile.ZipFile(cache / proof["url"].split("/")[-1]) as z:
                dest = licenses / "SNI.txt"
                dest.write_bytes(z.read("dotnet_library_license.txt"))
                text = dest.relative_to(p).as_posix()
        if name == "crypto":
            text = "runtime/renode/licenses/bc-csharp-license"
            url = "https://github.com/antmicro/bc-csharp/tree/1da38830ed4814795ddc7fc2ecd9ffaadb328697/crypto"
        if name in ("libtftp", "libtftp.Reference"):
            text = "runtime/renode/licenses/InpliTftpServer-license, " + additional_credits
            url = "https://github.com/antmicro/InpliTftpServer/tree/2a4877dce99fd7a30b85b5bf217c631538cd7086/libtftp"
        if name == "libtftp.Reference":
            role = "Reference alias of libtftp.dll, no second payload"
        if name == "libllvm-disas":
            text += ", runtime/renode/licenses/llvm-license"

        if name in extra:
            text = retain(cache / extra[name], "additional/" + extra[name])
            if not license:
                license = infer((cache / extra[name]).read_text(errors="replace"))
        data.append(
            dict(
                name=name,
                nuget=proof,
                version=version,
                license=license or "NOASSERTION",
                source=url,
                group=group,
                notice=text or "UNRESOLVED",
                purpose=role,
                portable=portable,
                installer=True,
                obligations=(
                    "Keep Apache License 2.0, NOTICE, upstream terms and change statements"
                    if group == "First party"
                    else (
                        "Owner review required. Retain license and copyright. Resolve source obligations before distribution"
                        if license in (None, "NOASSERTION")
                        or not text
                        or "GPL" in license
                        or "MPL" in license
                        else "Retain copyright, license and applicable notices. Review upstream conditions and bundled code"
                    )
                ),
            )
        )

    def retain(path, name):
        dest = licenses / name
        c.put(path, dest)
        return dest.relative_to(p).as_posix()

    entry(
        "SeedBench",
        c.VERSION,
        "Apache-2.0",
        "NOASSERTION",
        "First party",
        retain(root / "LICENSE", "SeedBench.txt") + ", " + retain(root / "NOTICE", "NOTICE.txt"),
        "Native desktop, SeedTiming, capture backend, generated plucks, icon, models and original examples",
    )
    # The standard library is linked independently of the Cargo lockfiles.
    rust = sp.check_output(["rustc", "-V"], text=True).split()[1]
    docs = Path(sp.check_output(["rustc", "--print", "sysroot"], text=True).strip()) / "share/doc/rust"
    report = docs / "COPYRIGHT-library.html"
    if not report.is_file():
        raise ValueError("Install Rust standard library copyright documentation for packaging")
    rust_notices = [retain(report, "rust/COPYRIGHT-library.html")]
    for name in ("Apache-2.0", "MIT", "LLVM-exception", "Unicode-3.0", "NCSA", "BSD-2-Clause", "ISC"):
        rust_notices.append(retain(docs / "licenses" / (name + ".txt"), "rust/" + name + ".txt"))
    entry(
        "Rust standard library",
        rust,
        "MIT OR Apache-2.0",
        "https://github.com/rust-lang/rust/tree/" + rust + "/library",
        "Rust",
        ", ".join(rust_notices),
        "Linked by the desktop and analyzer. Preserve file-level exceptions and dependency terms in COPYRIGHT-library.html.",
    )
    data[-1]["rustTargets"] = ["Native", "Timing"]
    additional_credits = retain(c.DIST / "notices/additional-credits.txt", "additional-credits.txt")
    with zipfile.ZipFile(cache / "nsis-3.13.zip") as toolchain:
        (licenses / "NSIS.txt").write_bytes(toolchain.read("nsis-3.13/COPYING"))
    entry(
        "NSIS",
        "3.13",
        "Zlib",
        "https://sourceforge.net/projects/nsis/files/NSIS%203/3.13/",
        "Installer",
        "licenses/NSIS.txt",
        "Upstream installer and uninstaller with solid zlib. Check any plug-in exceptions separately.",
        False,
    )
    entry(
        "CPython",
        "3.14.0",
        "Python-2.0",
        "https://www.python.org/downloads/release/python-3140/",
        "Python",
        "runtime/python/LICENSE.txt, " + retain(c.DIST / "notices/python-extensions.txt", "python-extensions.txt"),
        "Official embedded interpreter, standard library and Windows redistributable files",
    )
    ms = retain(c.DIST / "notices/microsoft.txt", "microsoft.txt")
    entry("Microsoft VC runtime in CPython", "14.42.34438.0", None,
          "https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files",
          "Python", ms, "Python CRT pair. vcruntime140.dll is also copied to the application and analyzer directories.")
    llvm = retain(cache / "capstone-5.0.6-llvm.txt", "Capstone-LLVM.txt")
    if not (licenses / "capstone.txt").is_file():
        raise FileNotFoundError("Capstone notice")
    entry("capstone", "5.0.6", "BSD-3-Clause AND NCSA AND MIT", "https://pypi.org/project/capstone/5.0.6/",
          "capstone", "licenses/capstone.txt, " + llvm + ", " + additional_credits,
          "Thumb disassembly. Review LLVM-derived code and bundled multi-architecture DLL")
    retain(cache / "gpl3.txt", "GPL-3.txt")
    entry(
        "GNU Arm Embedded Binutils",
        "10-2020-q4-major",
        "GPL-3.0-or-later",
        "https://developer.arm.com/downloads/-/gnu-rm",
        "Binutils",
        retain(
            c.TOOLCHAIN / "share/doc/gcc-arm-none-eabi/license.txt", "Arm-toolchain.txt"
        ),
        "objdump and c++filt. Provide exact matching source and build scripts before any external supply",
    )
    entry(
        "Renode",
        "1.17.1",
        "MIT",
        upstream,
        "Renode",
        "runtime/renode/licenses/renode-license",
        "Self-contained Windows x64 build e91f8232b",
    )
    entry(
        "tlib arm-m-le",
        "Renode 1.17.1",
        "LGPL-2.1-only",
        upstream,
        "Renode",
        "runtime/renode/licenses/tlib-license",
        "ARM translation. Audit exceptions, modifications, relinking and corresponding source",
    )
    tlib = "https://github.com/antmicro/tlib/tree/c04522a9c886ba743c77a86b0c879103a2ef46d0"
    entry("tlib SoftFloat and TCG", "c04522a9c886ba743c77a86b0c879103a2ef46d0", None,
          tlib, "Renode", retain(c.DIST / "notices/tlib-headers.txt", "tlib-headers.txt")
          + ", runtime/renode/licenses/tcg-license",
          "Per-file exceptions include SoftFloat derivatives and distinct code generator grants")
    entry(
        "libllvm-disas",
        "Renode 1.17.1",
        None,
        upstream,
        "Renode",
        "runtime/renode/licenses/libllvm-disas-license",
        "Renode disassembly support",
    )
    retain(cache / "dotnet-thirdparty.txt", "dotnet-thirdparty.txt")
    dotnet = retain(cache / "dotnet-license.txt", "dotnet.txt")
    lib = root / ".deps/libDaisy"
    sub = json.loads((p / "resources/examples/controls.json").read_bytes())[
        "submodules"
    ]
    entry(
        "libDaisy",
        c.REV,
        "MIT",
        "https://github.com/daisyaudio/libDaisy/tree/" + c.REV,
        "Examples",
        retain(lib / "LICENSE", "libDaisy.txt"),
        "Linked into first-party examples",
    )
    modules = configparser.RawConfigParser()
    modules.read(lib / ".gitmodules", encoding="utf-8")
    origins = {modules[s]["path"]: modules[s]["url"] for s in modules.sections()}
    for row in sub:
        sha, path, *_ = row.split()
        if "test" in path:
            continue
        f = next((lib / path).glob("LICENSE*"), None)
        name = path.split("/")[-1]
        url = origins[path]
        entry(
            name,
            sha,
            None,
            url,
            "Examples",
            retain(f, name + ".txt") if f else None,
            "Pinned firmware library input. Check linkage against maps",
        )
        if name == "STM32_USB_Device_Library":
            data[-1].update(portable=False, installer=False,
                            purpose="Build input only. Release demos omit USB middleware. Retain SLA0044 for review.")
    # The Host header is bundled directly in libDaisy, outside the Device submodule.
    entry(
        "STM32_USB_Host_Library",
        c.REV,
        None,
        "https://github.com/daisyaudio/libDaisy/blob/" + c.REV
        + "/Middlewares/ST/STM32_USB_Host_Library/Core/Inc/usbh_def.h",
        "Examples",
        "licenses/STM32_USB_Device_Library.txt",
        "Header input usbh_def.h, Copyright (c) 2015 STMicroelectronics. All rights reserved. "
        "Review SLA0044 for Host usage. Device terms retained for reference. No live USB objects identified.",
        False,
    )
    data[-1]["installer"] = False
    entry(
        "GNU Arm embedded runtime",
        "10-2020-q4-major",
        None,
        "https://developer.arm.com/downloads/-/gnu-rm",
        "Examples",
        "licenses/Arm-toolchain.txt",
        "newlib and GCC runtime. Audit archive members and runtime exceptions",
    )

    def infer(text):
        if (
            "Permission is hereby granted, free of charge" in text
            and "THE SOFTWARE IS PROVIDED" in text
        ):
            return "MIT"
        if "Apache License" in text and "Version 2.0" in text:
            return "Apache-2.0"
        if "Mozilla Public License" in text and "2.0" in text:
            return "MPL-2.0"
        return None

    deps = json.loads((ren / "Renode.deps.json").read_bytes())
    graph = list(deps["targets"].values())[-1]
    mapping = {}
    texts = {
        s.name.lower().removesuffix("-license"): s
        for s in notices.iterdir()
        if s.is_file()
    }
    for key, v in graph.items():
        name, version = key.split("/")
        if name == "Renode":
            continue
        names = [
            Path(f).name
            for kind in ("runtime", "native", "resources")
            for f in v.get(kind, {})
        ]
        if not names:
            continue
        for n in names:
            mapping[n] = key
        pack = name.startswith("runtimepack.")
        nuget = deps["libraries"][key]["type"] == "package"
        url = "https://www.nuget.org/packages/" + key if nuget else upstream
        alias = {
            "PacketDotNet": "packet.net",
            "OptionsParser": "options-parser",
            "K4os.Compression.LZ4": "lz4",
            "Xwt.Gtk3": "xwt",
            "Xwt.WPF": "xwt",
            "IronPython.Reference": "ironpython",
        }
        f = next(
            (
                texts[k]
                for k in [name.lower(), alias.get(name, "")]
                + [Path(n).stem.lower() for n in names]
                if k in texts
            ),
            None,
        )
        text = f.relative_to(p).as_posix() if f else None
        lic = infer(f.read_text(errors="replace")) if f else None

        if name in (
            "CoSimulationPlugin",
            "SampleCommandPlugin",
            "SystemCPlugin",
            "TracePlugin",
            "WiresharkPlugin",
        ):
            text = "runtime/renode/licenses/renode-license"
        if (
            pack
            or name.startswith("System.")
            or name.startswith("Microsoft.CodeAnalysis")
        ):
            text = text or dotnet
            if pack:
                pack_proof = packs[key]
                members = {Path(path).name: sha for path, sha in pack_proof["files"].items()}
                actual = {filename: c.digest(ren / filename) for filename in names if (ren / filename).is_file()}
                if members != actual:
                    raise ValueError("Unexpected framework payload " + key)
                lic = pack_proof["expression"]
                url = "https://www.nuget.org/packages/" + key.removeprefix("runtimepack.")
                text = ms if lic is None else dotnet + ", licenses/dotnet-thirdparty.txt"
        if nuget and not pack and key in packs:
            proof = packs[key]
            matched = {Path(path).name: sha for path, sha in proof["files"].items()}
            if matched != {n: c.digest(ren / n) for n in names if (ren / n).is_file()}:
                raise ValueError("Unexpected assembly " + key)
            lic = proof["expression"] or lic
        entry(
            name,
            version,
            lic,
            url,
            "Framework" if pack else "Renode",
            text,
            "Renode runtime graph. Check mixed notices against pinned release",
        )
        data[-1]["files"] = names
    c.write(c.WORK / "managed.json", mapping)
    # Preserve separate link scopes when the CLI and desktop pin different graphs.
    crates, normal, build = {}, {}, set()
    for name, group in (("desktop-native", "Native"), ("timing", "Timing")):
        target = "x86_64-pc-windows-msvc"
        manifest = ["--locked", "--manifest-path", name + "/Cargo.toml"]
        metadata = json.loads(sp.check_output(["cargo", "metadata", *manifest,
                                               "--format-version", "1", "--filter-platform", target]))
        for crate in metadata["packages"]:
            crates[crate["id"]] = crate

        def tree(edges):
            lines = sp.check_output(["cargo", "tree", *manifest, "--target", target,
                "--edges", edges, "--prefix", "none", "--format", "{p}"], text=True)
            return set(lines.replace(" (*)", "").splitlines())

        for ident in tree("normal,no-proc-macro"):
            normal.setdefault(ident, []).append(group)
        build.update(tree("normal,build"))
    seen = {}
    for crate in crates.values():
        if not crate["source"]:
            continue
        folder = Path(crate["manifest_path"]).parent
        source = "https://crates.io/crates/" + crate["name"] + "/" + crate["version"]
        found = []
        for file in folder.iterdir():
            if not file.is_file() or not re.match(
                r"^(license|licence|notice|copying|copyright|unlicense)",
                file.name,
                re.I,
            ):
                continue
            h = c.digest(file)
            if h not in seen:
                seen[h] = retain(file, "rust/" + h[:16] + ".txt")
            found.append(seen[h])
        if crate["name"] == "tracing-core":
            # Also retain the nested spin notice even where target optimization excludes it.
            found.append(retain(folder / "src/spin/LICENSE", "rust/tracing-core-spin.txt"))
        if crate["name"] == "epaint_default_fonts":
            fonts = folder / "fonts"
            ttf = {f.name: f for f in fonts.glob("*.ttf")}
            if set(ttf) != {"Hack-Regular.ttf", "NotoEmoji-Regular.ttf", "Ubuntu-Light.ttf",
                            "emoji-icon-font.ttf"}:
                raise ValueError("Review changed epaint fonts and their attribution")
            app = (p / "SeedBench.exe").read_bytes()
            if any(f.read_bytes() not in app for f in ttf.values()):
                raise ValueError("Default font set differs from the Windows notice")
            optional = root / ".deps/JetBrainsMono-Regular.ttf"
            if optional.is_file() and optional.read_bytes() in app:
                raise ValueError("Optional font in native image. Review license and scope.")
            found.append(additional_credits)
            for f in sorted(fonts.glob("*.txt")):
                found.append(retain(f, "fonts/" + f.name))
        entry(
            crate["name"],
            crate["version"],
            (crate["license"] or "").replace("/", " OR "),
            source,
            "Rust",
            ", ".join(found),
            "Windows Cargo closure including build dependencies and font resources where applicable",
        )
        key = crate["name"] + " v" + crate["version"]
        kind = ("native link input" if key in normal else
                "build or procedural macro" if key in build else "metadata only")
        data[-1]["rustTargets"] = normal.get(key, [])
        if crate["name"] == "epaint_default_fonts":
            data[-1]["purpose"] = ("Embedded Hack Regular, Noto Emoji Regular, Ubuntu Light and "
                                    "emoji-icon-font each retain separate terms. " + data[-1]["purpose"])
        data[-1]["purpose"] = kind + " " + ", ".join(normal.get(key, [])) + ". " + data[-1]["purpose"]
        data[-1]["portable"] = data[-1]["installer"] = key in normal
    for d in data:
        if d["notice"] == "UNRESOLVED":
            raise ValueError("No notice for " + d["name"])
        if d.get("files"):
            d["present"] = [n for n in d["files"] if (ren / n).is_file()]
            d["purpose"] = ("Managed runtime or dynamic load. " if d["present"] else "No root DLL. ") + d["purpose"]
        d["optional"] = d["group"] in ("Examples", "Installer")
        d["optimization"] = {
            "Framework": "Keep host and compile references together",
            "Renode": "Preserve dynamic plugins, review alternate supported headless builds",
            "Python": "Keep standard-library archive and dynamic codecs",
            "Examples": "Omit debug data and verify flash bytes",
            "Rust": "Review static feature reachability before enabling LTO",
            "Binutils": "Consider validated library alternatives for both tools",
        }.get(d["group"], "Keep notices and review the packaging boundary")
    lines = [
        f"SeedBench {c.VERSION} • Internal evaluation only",
        "Independent community project. No affiliation, sponsorship or endorsement by Electrosmith or Antmicro.",
        "Original project contributions under Apache-2.0. No binary redistribution clearance.",
        "Font, Capstone M68K and libtftp credits are in licenses/additional-credits.txt.",
        "Read each component's own notices, including licenses/fonts and the separate LLVM exceptions.",
        "MIT and other identifiers on Renode subcomponents inferred from included headers are provisional.",
        "Retain all upstream notices under runtime/renode/licenses and licenses, including bundled exceptions.",
        "NOASSERTION and UNRESOLVED mark incomplete or mixed attributions. Corresponding source is not bundled.",
        "Review GPL binutils, LGPL tlib, .NET, Windows runtime files, fonts, firmware libraries and installer plug-ins.",
    ]
    for d in data:
        lines.extend(
            [
                "",
                d["name"] + " " + d["version"] + " · " + d["license"],
                d["source"],
                d["notice"],
                d["purpose"],
                d["obligations"],
            ]
        )
    text = "\n".join(lines) + "\n"
    (p / "THIRD_PARTY_NOTICES.txt").write_text(text, encoding="utf-8")
    c.put(p / "THIRD_PARTY_NOTICES.txt", c.RELEASE / "THIRD_PARTY_NOTICES.txt")
    c.write(c.WORK / "components.json", data)
    stamp = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    doc = dict(
        spdxVersion="SPDX-2.3",
        dataLicense="CC0-1.0",
        SPDXID="SPDXRef-DOCUMENT",
        name="SeedBench internal Windows evaluation",
        documentNamespace="https://spdx.invalid/seedbench/"
        + hashlib.sha256((text + stamp).encode()).hexdigest(),
        creationInfo=dict(created=stamp, creators=[f"Tool: SeedBench-package-{c.VERSION}"]),
        packages=[],
        relationships=[],
    )
    for i, d in enumerate(data):
        ident = "SPDXRef-Package-" + str(i)
        doc["packages"].append(
            dict(
                SPDXID=ident,
                name=d["name"],
                versionInfo=d["version"],
                downloadLocation=d["source"],
                filesAnalyzed=False,
                licenseDeclared=d["license"],
                licenseConcluded="NOASSERTION",
                copyrightText="NOASSERTION",
                comment=d["purpose"] + " | " + d["notice"] + " | " + d["obligations"],
            )
        )
        doc["relationships"].append(
            dict(
                spdxElementId=("SPDXRef-DOCUMENT" if not i else "SPDXRef-Package-0" if d["installer"]
                               else ident),
                relationshipType=("DESCRIBES" if not i else "DEPENDS_ON" if d["installer"]
                                  else "BUILD_DEPENDENCY_OF"),
                relatedSpdxElement=ident if d["installer"] else "SPDXRef-Package-0",
            )
        )
    sys.path.insert(0, str(cache / "verify"))
    import jsonschema

    jsonschema.validate(doc, json.loads((cache / "schema.json").read_bytes()))
    c.write(c.RELEASE / "SBOM.spdx.json", doc)
    print("SPDX schema passed", len(data))
    for dest in (p, c.RELEASE):
        c.put(c.DIST / "notices/redistribution.md", dest / "REDISTRIBUTION_REVIEW.md")
    table = ["# Windows distribution inputs", "", "See REDISTRIBUTION_REVIEW.md before any redistribution.",
             "", "Input | Version | Declaration | Evidence | Scope", "---|---|---|---|---"]
    for d in data:
        proof = d["nuget"]
        detail = (proof["member"] + " SHA256 " + proof["dllSHA256"]) if proof else d["notice"]
        label = f"[{d['name']}]({d['source']})" if d['source'].startswith('https://') else d['name']
        table.append(f"{label} | {d['version']} | {d['license']} | {detail} | {d['purpose']}")
    for dest in (p, c.RELEASE):
        (dest / "DEPENDENCIES.md").write_text("\n".join(table)+"\n", encoding="utf-8")
    # Render copies for the offline payload without source-only images and relative links.
    for src, dest in [("getting-started/first-project", "First_steps"), ("user-guide/performance", "Timing")]:
        guide = (root / ("docs/" + src + ".md")).read_text(encoding="utf-8")
        guide = re.sub(r"^!\[.*?\]\(.*?\)\s*|^\[Try another example\].*$", "", guide, flags=re.M)
        guide = re.sub(r"\[([^]]+)\]\((?!https?://)[^)]+\)", r"\1", guide)
        (p / (dest + ".md")).write_text(guide.strip() + "\n", encoding="utf-8")
