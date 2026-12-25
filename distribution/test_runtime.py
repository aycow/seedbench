"""Test only the packaged worker and executables, including relocation. No audio devices."""

import os, subprocess as sp, sys, json, hashlib, time, wave, tempfile, shutil, traceback, base64
from pathlib import Path
from contextlib import contextmanager

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "out/seedbench"
DATA = Path(tempfile.gettempdir()) / "SeedBench M24 QA Ω"
DEFAULT = DATA / "Portable Ω"


def environment():
    env = {
        key: os.environ[key]
        for key in (
            "SystemRoot",
            "WINDIR",
            "ComSpec",
            "SystemDrive",
            "PROCESSOR_ARCHITECTURE",
            "NUMBER_OF_PROCESSORS",
            "USERPROFILE",
            "PROGRAMDATA",
            "TEMP",
            "TMP",
        )
        if key in os.environ
    }
    env.update(
        PATH=str(Path(env["SystemRoot"]) / "System32"),
        LOCALAPPDATA=str(DATA / "Local"),
        APPDATA=str(DATA / "Roaming"),
    )
    for item in ("LOCALAPPDATA", "APPDATA"):
        Path(env[item]).mkdir(exist_ok=True, parents=True)
    return env


@contextmanager
def backend(home, env=None):
    env = environment() if env is None else env
    with sp.Popen(
        [
            home / "runtime/python/python.exe",
            "-I",
            "-B",
            "-X",
            "utf8",
            "-u",
            home / "runtime/launch.py",
        ],
        cwd=DATA,
        env=env,
        stdin=sp.PIPE,
        stdout=sp.PIPE,
        text=True,
        encoding="utf-8",
    ) as p:

        def call(op, **kwargs):
            print(json.dumps(dict(op=op, **kwargs)), file=p.stdin, flush=True)
            reply = json.loads(p.stdout.readline())
            if "error" in reply:
                raise ValueError(reply["error"])
            return reply["result"]

        try:
            yield call, p
        finally:
            p.stdin.close()
            if p.wait(20):
                raise RuntimeError("Backend exit failure")


def measure(home, keys):
    result = {}
    env = environment()
    data = DATA / "Projects"
    data.mkdir(exist_ok=True)
    t = time.perf_counter()
    with backend(home) as (call, p):
        assert call("info")["pads"]
        result["ready"] = time.perf_counter() - t
        demo = base64.b64decode(call("audio", path="demo"))
        source = data / "Input Ω.wav"
        with wave.open(str(source), "wb") as w:
            w.setparams((2, 2, 48000, 0, "NONE", ""))
            w.writeframes(demo)
        assert call("audio", path=str(source), binary=True) == len(demo)
        for key in keys:
            print("Testing", key, flush=True)
            r = result[key] = {}
            try:
                panel = dict(version=1, controls=[])
                board = "seed2-dfm" if key == "half" else "seed3"
                ref = "example:" + key
                if key == "controls":
                    panel = json.loads((ROOT / "hardware/example.json").read_bytes())
                if key[0].isupper():
                    (data / key).mkdir(exist_ok=True)
                    src = ROOT / "out/compat" / key
                    project = json.loads((src / "project.daisy").read_bytes())
                    for name in ("project.daisy", project["firmware"]):
                        shutil.copyfile(src / name, data / key / name)
                    ref = call("open", path=str(data / key / "project.daisy"))[
                        "firmware"
                    ]
                    panel = json.loads(
                        (
                            ROOT
                            / "compatibility/projects"
                            / key.split("-")[0]
                            / "hardware.json"
                        ).read_bytes()
                    )
                info = call("image", firmware=ref)
                if key[0].isupper():
                    assert info["hash"] == project["hash"]
                r["hash"] = info["hash"]
                opts = dict(firmware=ref, hash=info["hash"], panel=panel, board=board)
                if key in ("E03", "A01", "controls", "A05"):
                    initial = call("start", **opts, frames=512, blocks=4)
                    if key == "controls":
                        call("control", events=[dict(id="bypass", value=True)])
                    if key == "A05":
                        call("control", events=[dict(id="dial", value=1)])
                    time.sleep(2.5)
                    final = call("status")
                    call("stop")
                    assert (
                        final["health"]["instructions"]
                        > initial["health"]["instructions"]
                        and not final["fault"]
                    )
                    r["live"] = {
                        f: final.get(f)
                        for f in (
                            "rendered_frames",
                            "controls",
                            "file_prefill_s",
                            "file_backpressure_waits",
                            "file_pacing_slip_s",
                            "input_overruns",
                            "output_underruns",
                            "health",
                            "startup_s",
                            "initialization_s",
                        )
                    }
                    if key != "controls":
                        r["status"] = "PASS"
                        continue
                report = call(
                    "render",
                    **opts,
                    binary=True,
                    tail=8 if key.startswith("A02") else 96
                )
                target = data / (key + " output.wav")
                call("export", path=str(target))
                pcm = target.read_bytes()[44:]
                if key == "passthrough" or key.startswith("A02"):
                    assert pcm == bytes(len(pcm) - len(demo)) + demo
                r.update(report)
                r.update(sha256=hashlib.sha256(pcm).hexdigest(), bytes=len(pcm))
                if key in ("controls", "A02-stripped", "E02"):
                    profile = call("profile", **opts)
                    a = profile["cpu"]
                    r["profile"] = dict(
                        instructions=a["executed_instructions"],
                        callback=a["callback_address"],
                        folded=profile["folded_rows"],
                    )
                    assert a["executed_instructions"] and (
                        key != "controls" or a["callbacks"]
                    )
                r["status"] = "PASS"
            except Exception as e:
                r.update(status="FAIL", error=str(e)[-520:])
                traceback.print_exc()
            finally:
                print(key, r.get("status"), flush=True)
                (OUT / "runtime-results.json").write_text(json.dumps(result, indent=2))
    return result


if __name__ == "__main__":
    home = Path(sys.argv[1]).resolve()
    d = measure(
        home,
        sys.argv[2:]
        or "passthrough controls half delay ambience reverb biquad dsp A02 A02-stripped E02 E03 A01 A05 D03 X12 C02 X08".split(),
    )
    assert all(r["status"] == "PASS" for r in d.values() if isinstance(r, dict))
