"""Bounded Thumb-2 instruction boundaries for Cortex-M ELF profiling."""
import struct

from profiling.memory import inspect, section_table, symbol_tables, table_string


def _segments(data):
    """File-backed PT_LOAD ranges only. Exclude zero fill and non-code segments."""
    inspect(data)
    offset, = struct.unpack_from("<I", data, 28)
    count, = struct.unpack_from("<H", data, 44)
    blob = memoryview(data)
    for i in range(count):
        kind, pos, va, _, size, _, flags, _ = struct.unpack_from("<8I", data, offset + 32*i)
        if kind == 1 and flags & 1 and size:
            yield va, pos, blob[pos:pos+size]


def executable_segments(data):
    return [(va, code) for va, _, code in _segments(data)]


def width(first):
    # ARMv7-M A5.1. First halfword bits 15..11 are 11101, 11110 or 11111.
    return 4 if first >= 0xe800 else 2


def is_call(first, second):
    # BL (T1) or BLX register (T1). M-profile cannot switch to A32.
    return ((first & 0xf800 == 0xf000 and second & 0xd000 == 0xd000)
            or first & 0xff87 == 0x4780)


def call_site(segments, pc, instructions):
    """A translated block supplies its own boundary, even without symbols."""
    if pc & 1 or instructions <= 0:
        return None
    for start, code in segments:
        pos = pc - start
        if pos < 0 or pos + 2 * instructions > len(code):
            continue
        for _ in range(instructions):
            if pos + 2 > len(code):
                return None
            first, = struct.unpack_from("<H", code, pos)
            site = start + pos
            pos += width(first)
        if pos > len(code):
            return None
        second = struct.unpack_from("<H", code, pos-2)[0] if width(first) == 4 else 0
        return site if is_call(first, second) else None
    return None


def instructions(data):
    """Walk only $t spans. ARM ELF mapping symbols distinguish code from literals."""
    mappings = {}
    for va, pos, code in _segments(data):
        mappings.setdefault(va-pos, []).append((va, va+len(code)))
    headers, contents, _ = section_table(data)
    markers = {}
    for strings, entries in symbol_tables(headers, contents):
        for key, addr, _, flags, _, section in entries:
            if flags != 0 or not key or not 0 < section < len(headers):
                continue
            if strings[key:key+1] != b"$":
                continue
            kind = table_string(strings, key).partition(".")[0]
            if kind in ("$t", "$a", "$d"):
                markers.setdefault(section, {}).setdefault(addr, set()).add(kind)
    budget = 32 << 20
    for index, mapping in sorted(markers.items()):
        _, kind, flags, base, pos, size, *_ = headers[index]
        if kind != 1 or flags & 6 != 6:  # SHT_PROGBITS, SHF_ALLOC and SHF_EXECINSTR
            continue
        budget -= size
        if budget < 0:
            raise ValueError("Executable sections exceed 32 MiB")
        if not any(start <= base and base + size <= end
                   for start, end in mappings.get(base-pos, ())):
            raise ValueError("Code section outside file-backed executable mapping")
        ends = sorted(pc for pc in mapping if base <= pc < base + size) + [base + size]
        for pc, end in zip(ends, ends[1:]):
            if mapping[pc] != {"$t"} or pc & 1:
                continue
            while pc + 2 <= end:
                offset = pos + pc - base
                first, = struct.unpack_from("<H", data, offset)
                n = width(first)
                if pc + n > end:
                    break
                second = struct.unpack_from("<H", data, offset+2)[0] if n == 4 else 0
                yield pc, first, second
                pc += n


def predicate_sites(data):
    # IT T1 has a nonzero mask. BFx0 includes hints (NOP, YIELD, WFE...).
    sites = []
    for pc, first, _ in instructions(data):
        if first & 0xff00 == 0xbf00 and first & 15 and first & 0xf0 != 0xf0:
            sites.append(pc)
            if len(sites) > 4096:
                return []
    return sorted(sites)
