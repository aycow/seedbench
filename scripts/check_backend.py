"""Optional PortAudio adapter checks. Never open a physical audio device."""
from pathlib import Path
import sys
from types import SimpleNamespace
from unittest.mock import patch

from cffi import FFI

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from live.devices import duplex, sd
from live.engine import Engine, SIZES
from check_profiles import check


def check_adapter():
    ffi = FFI()
    with patch.object(sd, "check_input_settings") as inputs, \
         patch.object(sd, "check_output_settings") as outputs, \
         patch.object(sd, "RawStream") as stream:
        for size in SIZES:
            engine = Engine(None, size, 4*size, size)
            duplex(engine, 2, 5)
            inputs.assert_called_with(device=2, channels=2, dtype="int16", samplerate=48000)
            outputs.assert_called_with(device=5, channels=2, dtype="int16", samplerate=48000)
            options = stream.call_args.kwargs
            check(options["device"] == (2, 5) and options["blocksize"] == size, "Device or size")
            block = size*4
            source, dest = [ffi.buffer(ffi.new("char[]", block)) for _ in range(2)]
            source[:] = b"x"*block
            dest[:] = b"y"*block
            status = SimpleNamespace(input_overflow=True, output_underflow=True)
            options["callback"](source, dest, size, None, status)
            check(not any(dest[:]), "Startup mute")
            check(engine.backend_input_overflows == engine.backend_output_underflows == 1,
                  "Backend flags")
            engine.muted = False
            engine.output.put(bytes([1])*block)
            options["callback"](source, dest, size, None, status)
            check(dest[:] == bytes([1])*block and engine.input.used == size*2, "CFFI copy")
        try:
            duplex(Engine(None, synthetic=True), 2, 5)
        except ValueError:
            pass
        else:
            raise AssertionError("Unprotected engine reached device adapter")
        check(stream.call_count == len(SIZES), "Unexpected open")
    print("PASS synthetic PortAudio adapter, CFFI, flags, mute and size checks")


if __name__ == "__main__":
    check_adapter()
