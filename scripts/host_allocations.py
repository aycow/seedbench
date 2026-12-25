"""Isolate Python payload copies from socket and emulator costs."""
import json
import struct
import tracemalloc

from run import OUT, ROOT
from hardware.session import Session


class Peer:
    def __init__(self, frames):
        self.reply = bytes(frames*4)+struct.pack("<Q", 100)

    def sendall(self, payload):
        pass

    def recv(self, count):
        return self.reply

    def recv_into(self, buf):
        buf[:] = self.reply
        return len(buf)


def peak_bytes(action):
    # Start tracing after allocating reusable storage. Do not trigger GC.
    action()
    tracemalloc.start()
    try:
        for _ in range(1000):
            action()
        current, peak = tracemalloc.get_traced_memory()
        return dict(current=current, peak=peak)
    finally:
        tracemalloc.stop()


def test(frames):
    session = Session(ROOT, "", "")
    session.sock = Peer(frames)
    data = bytearray(frames*4)
    dest = bytearray(len(data))
    original = peak_bytes(lambda: session.exchange(data))
    reused = peak_bytes(lambda: session.exchange_into(data, dest))
    return dict(frames=frames, original=original, reused=reused,
                persistent_payload_bytes=len(session._tx)+len(session._rx))


if __name__ == "__main__":
    results = [test(n) for n in (64, 256, 512, 1024, 4096)]
    print(results)
    OUT.mkdir(exist_ok=True)
    (OUT/"host-allocations.json").write_text(json.dumps(results, indent=2)+"\n")
