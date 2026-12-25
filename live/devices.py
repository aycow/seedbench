"""Optional PortAudio backend. Never open a device during enumeration."""
import sys
import sounddevice as sd

from .engine import RATE


def devices():
    apis = sd.query_hostapis()
    return [dict(id=i, name=d["name"], api=apis[d["hostapi"]]["name"],
                 inputs=d["max_input_channels"], outputs=d["max_output_channels"],
                 default_rate=d["default_samplerate"])
            for i, d in enumerate(sd.query_devices())]


def duplex(engine, input_device, output_device):
    if engine.synthetic or sys.byteorder != "little":
        raise ValueError("Physical streams require protected output and a little-endian host")
    sd.check_input_settings(device=input_device, channels=2, dtype="int16", samplerate=RATE)
    sd.check_output_settings(device=output_device, channels=2, dtype="int16", samplerate=RATE)

    def callback(indata, outdata, frames, timing, status):
        if status.input_overflow:
            engine.backend_input_overflows += 1
        if status.output_underflow:
            engine.backend_output_underflows += 1
        engine.callback(indata, outdata)

    return sd.RawStream(device=(input_device, output_device), channels=2, dtype="int16",
                        samplerate=RATE, blocksize=engine.frames, callback=callback)
