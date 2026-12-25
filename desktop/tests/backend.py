"""End-to-end pipe integration. No device opens or audio playback."""
import base64
import json
from pathlib import Path
import subprocess
import sys
import time
from tempfile import TemporaryDirectory

root = Path(__file__).resolve().parents[2]
with subprocess.Popen([sys.executable, "-u", "scripts/desktop_host.py"],cwd=root,stdin=subprocess.PIPE,
                      stdout=subprocess.PIPE,text=True,encoding="utf8") as worker:
    def call(op, **kw):
        print(json.dumps(dict(op=op,**kw)),file=worker.stdin,flush=True)
        res = json.loads(worker.stdout.readline())
        if "error" in res:
            raise ValueError(res["error"])
        return res["result"]

    clip = base64.b64decode(call("audio",path="demo"))
    for name in ("passthrough", "controls", "biquad", "delay", "reverb"):
        ref = "example:"+name
        meta = call("image",firmware=ref)
        ident = dict(firmware=ref,hash=meta["hash"])
        panel = json.loads((root/"hardware/example.json").read_text()) if name=="controls" else dict(version=1,controls=[])
        result = call("render",panel=panel,**ident)
        raw = base64.b64decode(result["pcm"])
        assert len(raw)==len(clip)+96*4 and any(raw)
        if name=="passthrough":
            assert raw==bytes(96*4)+clip
            with TemporaryDirectory() as folder:
                file=Path(folder)/"render.wav"
                call("export",path=str(file))
                assert file.read_bytes()[44:]==raw
        print(name, "PASS", len(raw)//4, result["speed"],flush=True)
        if name=="controls":
            report=call("profile",overhead=True,**ident)
            assert report["cpu"]["counter_delta"]==0 and report["folded"] and report["audio"]["completed"]
            print("profile",report["audio"]["completed"],"callbacks",flush=True)
            start=call("start",panel=panel,frames=512,blocks=4,record=True,**ident)
            call("control",events=[dict(id="bypass",value=True)])
            time.sleep(1.8)
            status=call("status")
            assert status["pid"]==start["pid"] and status["controls"]["bypassLED"]["value"]
            assert status["scope"] and status["muted"] and not status["fault"]
            assert call("pause")["paused"]
            assert not call("pause")["paused"]
            assert call("stop")["state"]=="stopped"
            print("PASS pause, resume, outputs, scope, controls",flush=True)
    worker.stdin.close()
