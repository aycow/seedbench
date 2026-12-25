"""Compare the seven benchmark and fourteen matrix reports across two runs."""
import argparse
import json
from pathlib import Path
import zipfile

from build import BENCHMARKS


def read_reports(path):
    names = [f"{target}.profile.json" for target in ("passthrough", "half", *BENCHMARKS)]
    if path.is_dir():
        return {name: json.loads((path/name).read_bytes()) for name in names}
    with zipfile.ZipFile(path) as archive:
        return {name: json.loads(archive.read(name)) for name in names}


def compare(before, after):
    failures = []
    for name, old in before.items():
        new = after[name]
        for item in (new, old):
            item.pop("host_wall_seconds")
        # M12 predates the separate scheduled cadence. Compare it for modern pairs.
        if "scheduled_hz" not in old["audio"]:
            new["audio"].pop("scheduled_hz", None)
        # Legacy benchmark reports predate the M19 signature field. All
        # reference callbacks are planar. Compare inferred layouts directly.
        if "callback_layout" not in old["cpu"] and "callback_layout" in new["cpu"]:
            old["cpu"]["callback_layout"] = "planar" if old["cpu"]["callback_address"] else None
        changed = sorted(k for k in old.keys() | new.keys()
                         if k not in old or k not in new or old[k] != new[k])
        if changed:
            failures.append(f"{name} differs in {', '.join(changed)}")
    if failures:
        raise ValueError("\n".join(failures))
    print("PASS", len(before), "matching configuration, execution, memory and event reports")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path, help="directory or ZIP with reports at its root")
    parser.add_argument("after", type=Path, help="directory or ZIP with reports at its root")
    args = parser.parse_args()
    compare(read_reports(args.before), read_reports(args.after))
