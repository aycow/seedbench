"""Inspect a firmware candidate before attempting a Renode boot."""
import argparse
import hashlib
import json
import struct
from pathlib import Path


def inspect(data):
    header = struct.Struct("<16sHHIIIIIHHHHHH")
    if len(data) < header.size:
        raise ValueError("truncated ELF header")
    ident, kind, arch, version, entry, offset, _, _, size, stride, count, *_ = header.unpack_from(data)
    if ident[:7] != b'\x7fELF\x01\x01\x01' or (kind, arch, version) != (2, 40, 1):
        raise ValueError("expected a little-endian ARM ELF32 executable")
    if size != header.size or stride != 32 or offset < size or offset + count * stride > len(data):
        raise ValueError("invalid program header table")
    segments = []
    executable_entry = False
    for index in range(count):
        typ, pos, va, pa, length, memory, flags, _ = struct.unpack_from("<8I", data, offset + index * stride)
        if typ != 1:
            continue
        if length > memory or pos + length > len(data) or va + memory > 2**32 or pa + length > 2**32:
            raise ValueError("invalid load segment")
        executable_entry |= bool(flags & 1 and va <= (entry & ~1) < va + length)
        segments.append(dict(vma=hex(va), lma=hex(pa), file_bytes=length, memory_bytes=memory))
    if not executable_entry:
        raise ValueError("entry outside file-backed executable code")
    return dict(sha256=hashlib.sha256(data).hexdigest(), entry=hex(entry), segments=segments)


def handoff(data):
    """Model the Daisy v6.1 application entry contract for stock BOOT_* layouts.

    Renode still loads the original ELF and reads the reset PC and MSP from
    its vectors. Never infer a vector from a symbol, filename or callback.
    """
    info = inspect(data)
    entry = int(info["entry"], 16)
    if 0x08000000 <= entry < 0x08020000:
        return []
    count = struct.unpack_from("<H", data, 44)[0]
    start = struct.unpack_from("<I", data, 28)[0]
    for i in range(count):
        kind, offset, va, pa, size, _, flags, _ = struct.unpack_from("<8I", data, start+32*i)
        if kind != 1 or va != pa or va not in (0x24000000, 0x90040000):
            continue
        if size < 8 or not flags & 1 or not va <= entry < va+size:
            continue
        sp, reset = struct.unpack_from("<II", data, offset)
        if not (sp % 8 == 0 and (0x20000000 < sp <= 0x20020000 or
                                0x24000000 < sp <= 0x24080000)
                and reset & 1 and reset == (entry | 1)):
            raise ValueError("Invalid Daisy boot application vectors")
        # Never overwrite file-backed data in the backup SRAM handoff area.
        if any(int(seg["lma"], 16) < 0x3880000c and seg["file_bytes"]
               and int(seg["lma"], 16)+seg["file_bytes"] > 0x38800008
               for seg in info["segments"]):
            raise ValueError("ELF conflicts with Daisy boot handoff")
        return [f"cpu InitVectorTableOffset {va:#x}", f"cpu VectorTableOffset {va:#x}",
                # Daisy BootInfo.version in backup SRAM and full CP10/CP11 access.
                "sysbus WriteDoubleWord 0x38800008 3",
                "sysbus WriteDoubleWord 0xe000ed88 0x00f00000 cpu"]
    raise ValueError("Unsupported boot layout. Expected flash, Daisy SRAM or QSPI vectors")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(inspect(args.elf.read_bytes()), indent=2))
    except (OSError, ValueError) as error:
        parser.error(str(error))
