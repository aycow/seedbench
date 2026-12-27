"""Check exact local documentation targets and desktop panels without a network."""

import argparse
import ast
import json
import os
import posixpath
import re
import sys
import zipfile
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
GUIDES = ("getting-started", "user-guide", "development", "compatibility")
PAGES = (
    "README.md", "CONTRIBUTING.md", "CHANGELOG.md", "CODE_OF_CONDUCT.md",
    "ROADMAP.md", "SECURITY.md", "THIRD_PARTY_NOTICES.md", "examples/README.md",
    "desktop-native/README.md", "hardware-assets/README.md",
)


def files_in_tree():
    excluded = {".git", ".deps", ".venv", "out", "node_modules", "target", "__pycache__"}
    for root, dirs, files in os.walk(ROOT):
        dirs[:] = [name for name in dirs if name not in excluded]
        for name in files:
            path = Path(root, name)
            if path.is_symlink():
                continue
            rel = path.relative_to(ROOT).as_posix()
            yield rel


def visible(text):
    fence = None
    for line in text.splitlines():
        start = re.match(r"^ {0,3}(\x60{3,}|~{3,})", line)
        if fence:
            if line.strip().rstrip(fence[0]) == "" and len(line.strip()) >= len(fence):
                fence = None
        elif start:
            fence = start[1]
        else:
            yield re.sub(r"(\x60+)(.+?)\1", r"\2", line)


def anchors(lines):
    seen = set()
    for line in lines:
        m = re.match(r"^ {0,3}#{1,6}\s+(.+?)\s*$", line)
        if m:
            heading = re.sub(r"\[([^]]+)\]\([^)]*\)", r"\1", m[1])
            base = re.sub(r"[^\w -]", "", heading.lower().strip()).replace(" ", "-")
            slug, i = base, 0
            while slug in seen:
                i += 1
                slug = f"{base}-{i}"
            seen.add(slug)
    return seen


def inspect_links(names, read):
    """Use the supplied member names for case-sensitive checks, even on Windows."""
    files = set(names)
    docs = {n: list(visible(read(n))) for n in files if n.lower().endswith(".md")}
    ids = {n: anchors(lines) for n, lines in docs.items()}
    links = fragments = 0
    errors = [f"Missing {n}" for n in PAGES if n not in files]
    for folder in GUIDES:
        if not any(n.startswith(f"docs/{folder}/") for n in docs):
            errors.append(f"No pages in docs/{folder}")
    # Inline links and images, plus reference definitions. External URLs stay offline.
    pattern = re.compile(r'(?:\]\(\s*|<img\b[^>]*?\bsrc="(?=[^"]+")|^ {0,3}\[[^\]]+\]:\s*)(?:<([^>]+)>|([^\s)"]+))')
    for source in sorted(docs):
        for line in docs[source]:
            for match in pattern.finditer(line):
                target = match[1] or match[2]
                url = urlsplit(target)
                if url.scheme in ("http", "https"):
                    continue
                links += 1
                rel = unquote(url.path)
                dest = posixpath.normpath(posixpath.join(posixpath.dirname(source), rel)) if rel else source
                if (url.scheme or url.netloc or "\\" in rel or rel.startswith("/") or
                        dest == ".." or dest.startswith("../") or dest not in files):
                    errors.append(f"{source} -> {target}")
                    continue
                if url.fragment and dest in docs:
                    fragments += 1
                    if unquote(url.fragment) not in ids[dest]:
                        errors.append(f"Missing heading: {source} -> {target}")
    print(f"{len(docs)} Markdown pages, {links} local links, {fragments} heading links checked")
    return errors


def check_links(archive=None):
    if archive:
        with zipfile.ZipFile(archive) as z:
            names = [f.filename for f in z.infolist() if not f.is_dir()]
            if len(names) != len({n.casefold() for n in names}):
                return ["Duplicate or case-colliding ZIP members"]
            return inspect_links(names, lambda n: z.read(n).decode("utf-8-sig"))
    return inspect_links(files_in_tree(), lambda n: (ROOT / n).read_text(encoding="utf-8-sig"))


def read_json(path):
    return json.loads(path.read_bytes())


def check_projects(schema):
    sys.path.insert(0, str(ROOT))
    from hardware.board import validate

    backend = ast.parse((ROOT / "scripts/desktop_host.py").read_bytes())
    source = next(
        node.value for node in backend.body
        if isinstance(node, ast.Assign)
        and any(isinstance(t, ast.Name) and t.id == "EXAMPLES" for t in node.targets)
    )
    if not (isinstance(source, ast.BinOp) and isinstance(source.op, ast.Add)
            and isinstance(source.left, ast.Name) and source.left.id == "MINIMAL_ONLY"):
        raise ValueError("Check SDK and packaged example declarations")
    examples = ast.literal_eval(source.right)
    minimal = next(ast.literal_eval(n.value) for n in backend.body
                   if isinstance(n, ast.Assign) and any(isinstance(t, ast.Name) and t.id == "MINIMAL_ONLY"
                   for t in n.targets))
    if set(minimal) != {"filter", "echo", "diagnostic"} or set(minimal) & set(examples):
        raise ValueError("Check minimal example selection")
    panels = [read_json(ROOT / "hardware/example.json")]
    projects = sorted((ROOT / "examples").glob("*.daisy"))
    if {path.stem for path in projects} != set(examples) - {"half"}:
        raise ValueError("Demo configurations and desktop examples disagree")
    for path in projects:
        project = read_json(path)
        if (project["version"] != 1 or project["board"] not in {"seed3", "seed2-dfm"}
                or project["firmware"] != "example:" + path.stem
                or project["audioFile"] != "demo" or project["hash"] != ""
                or not 0 <= project["tail"] <= 48000):
            raise ValueError(f"Unexpected assets or settings in {path.name}")
        controls = []
        for part in project["parts"]:
            kind = part["type"]
            control = {"id": part["id"], "type": kind}
            names = ["a", "b", "push"] if kind == "encoder" else ["pin"]
            for name, wire in zip(names, part["wires"], strict=True):
                control[name] = wire["pin"]
                if not re.fullmatch(r"#[0-9a-fA-F]{6}", wire["color"]):
                    raise ValueError(f"Invalid wire color in {path.name}")
            if kind not in ("encoder", "led", "pwm", "output"):
                control["initial"] = part["value"]
            controls.append(control)
        panels.append({"version": 1, "controls": controls})
    for panel in panels:
        validate(panel)
    if schema:
        sys.path.insert(0, str(ROOT / ".deps/m20/verify"))
        from jsonschema import Draft202012Validator

        spec = read_json(ROOT / "hardware/config.schema.json")
        Draft202012Validator.check_schema(spec)
        validator = Draft202012Validator(spec)
        for panel in panels:
            validator.validate(panel)
        for path in (ROOT / "timing/lab23").glob("*.schema.json"):
            Draft202012Validator.check_schema(read_json(path))
    print(f"{len(projects)} demo configurations checked, JSON Schema enabled = {schema}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--schema", action="store_true", help="Also check with jsonschema")
    parser.add_argument("--archive", type=Path, help="Check links within the exact public ZIP instead of the checkout")
    args = parser.parse_args()
    errors = check_links(args.archive)
    if not args.archive:
        check_projects(args.schema)
    elif args.schema:
        parser.error("Run --schema in the extracted checkout separately.")
    if errors:
        raise SystemExit("\n".join(errors))


if __name__ == "__main__":
    main()
