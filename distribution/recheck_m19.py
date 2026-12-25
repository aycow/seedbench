"""Fresh 104-case ARM rerun using the packaged Renode binaries, board models and session code.
The separate evaluator uses development Python, NumPy and addr2line, as in M19.
"""

import json, sys, tempfile, shutil, os, time
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor, as_completed

sys.dont_write_bytecode = (
    True  # The evaluator must leave the portable payload unchanged.
)
HOME = Path(sys.argv[1]).resolve()
ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [
    str(HOME / "runtime/backend"),
    str(ROOT / "compatibility"),
    str(ROOT / "scripts"),
]
from hardware.session import Session
from hardware.board import Board

assert Path(sys.modules["hardware.session"].__file__).resolve().is_relative_to(HOME)
import exercise, evaluate, catalog, run, sdram
from catalog import CASES, VARIANTS

original = ROOT / "out/compat"
reference = json.loads((ROOT / "out/M19-results.json").read_bytes())
results = {}
with tempfile.TemporaryDirectory(prefix="DaisyM20-") as tmp:
    root = Path(tmp)
    shutil.copytree(HOME / "runtime/models", root, dirs_exist_ok=True)
    run.ROOT = exercise.ROOT = root
    run.OUT = root / "out"
    run.RENODE = exercise.RENODE = HOME / "runtime/renode/renode.exe"
    catalog.OUT = exercise.OUT = evaluate.OUT = sdram.OUT = work = root / "out/compat"

    def test(pair):
        k, b = pair
        exercise.run(pair)
        retry = (work / k / b / "error.log").is_file()
        if retry:
            time.sleep(0.6)
            exercise.run(pair)
        if k == "D01":
            sdram.verify(b)
        outcome = evaluate.analyze(k, b)
        prior = reference["builds"][k]["boards"][b]
        capture = json.loads((work / k / b / "run.json").read_bytes())
        item = dict(
            retry=retry,
            id=k,
            board=b,
            status=outcome["status"],
            matched=prior["status"] == outcome["status"],
            metricMatch=outcome["metrics"] == prior["metrics"],
            sha256=capture.get("sha256"),
        )
        if "pcmSHA256" in prior.get("evidence", {}):
            item["pcmMatch"] = item["sha256"] == prior["evidence"]["pcmSHA256"]
        if not item["matched"]:
            item["reason"] = outcome["note"]
        return item

    for k in [*CASES, *VARIANTS]:
        b = reference["builds"][k]["build"]
        if b["status"] != "built":
            continue
        dest = work / k
        dest.mkdir(parents=True)
        for name in ("build.json", "upstream.elf"):
            shutil.copyfile(original / k / name, dest / name)
    jobs = []
    with ThreadPoolExecutor(max_workers=int(os.environ.get("M201_JOBS", "3"))) as executor:
        for k in sorted(work.iterdir()):
            for board in evaluate.BOARDS:
                jobs.append(executor.submit(test, (k.name, board)))
                time.sleep(0.25)
        for j in as_completed(jobs):
            v = j.result()
            results[v["id"] + "/" + v["board"]] = v
            (ROOT / "out/seedbench/validation/compatibility.json").write_text(
                json.dumps(results, indent=2)
            )
    assert len(results) == 104 and all(
        x["matched"] and x.get("pcmMatch", True) for x in results.values()
    )
    print("PASS", len(results), "comparisons", flush=True)
