"""ELF32 and GNU ld memory accounting, independent of the simulation driver."""
from bisect import bisect_left
import re
import struct
from profiling.itanium import display
from scripts.check_elf import inspect

# Physical Seed2 DFM address space, including otherwise empty banks.
BANKS = (
    ("ITCMRAM", 0, 64, "ram"), ("FLASH", 0x08000000, 128, "flash"),
    ("DTCMRAM", 0x20000000, 128, "ram"), ("SRAM", 0x24000000, 512, "ram"),
    ("RAM_D2", 0x30000000, 288, "ram"), ("RAM_D3", 0x38000000, 64, "ram"),
    ("BACKUP_SRAM", 0x38800000, 4, "ram"), ("QSPIFLASH", 0x90000000, 8192, "flash"),
    ("SDRAM", 0xc0000000, 65536, "sdram"),
)


def region(address, size=1):
    for name, start, kib, _ in BANKS:
        if start <= address and address + max(1, size) <= start + kib * 1024:
            return name
    return "unmapped"


def parse_map(text):
    _, found, config = text.partition("Memory Configuration")
    config, marker, layout = config.partition("Linker script and memory map")
    if not found or not marker:
        raise ValueError("Expected GNU ld memory configuration and layout")
    regions = {}
    for name, start, size in re.findall(r"(?m)^([\w.-]+)\s+(0x\w+)\s+(0x\w+)", config):
        regions[name] = dict(origin=int(start, 16), capacity=int(size, 16))
    sections = {}
    for name, vma, size, lma in re.findall(
            r"(?m)^(\.\S+)\s+(0x\w+)\s+(0x\w+)(?: load address (0x\w+))?", layout):
        sections[name] = dict(address=int(vma, 16), size=int(size, 16), load=int(lma or vma, 16))
    if not regions or not sections:
        raise ValueError("Empty GNU ld memory configuration or layout")
    return dict(regions=regions, sections=sections)


def table_string(data, start):
    end = data.find(b"\0", start, start + 4097)
    if start < 0 or end < 0:
        raise ValueError("Malformed ELF string table or name exceeds 4096 bytes")
    name = data[start:end].decode("utf8", errors="replace")
    if "\n" in name or "\r" in name:
        raise ValueError("ELF names must fit on one line")
    return name


def section_table(data):
    """Use after inspect has validated the ELF32 program header."""
    offset, = struct.unpack_from("<I", data, 32)
    stride, count, names = struct.unpack_from("<HHH", data, 46)
    if stride != 40 or names >= count or offset + stride * count > len(data):
        raise ValueError("Expected ELF32 section table")
    if count > 8192:
        raise ValueError("ELF exceeds 8192 sections")
    headers = [struct.unpack_from("<10I", data, offset + i * stride) for i in range(count)]

    def contents(index):
        if index >= count:
            raise ValueError("Invalid ELF section index")
        pos, size = headers[index][4:6]
        if pos + size > len(data):
            raise ValueError("Truncated ELF section")
        return data[pos:pos + size]

    return headers, contents, names


def symbol_tables(headers, contents):
    entries = 0
    for idx, header in enumerate(headers):
        if header[1] != 2:  # SHT_SYMTAB
            continue
        strings = contents(header[6])
        if header[9] != 16 or header[5] % 16:
            raise ValueError("Invalid ELF symbol table")
        entries += header[5] // 16
        if entries > 131072:
            raise ValueError("ELF exceeds 131072 symbol entries")
        yield strings, struct.iter_unpack("<IIIBBH", contents(idx))


def analyze(elf, map_path=None):
    data = elf.read_bytes()
    info = inspect(data)
    headers, contents, names = section_table(data)
    strings = contents(names)
    mapping = parse_map(map_path.read_text(errors="replace")) if map_path else None
    sections, symbols, warnings = {}, [], []
    banks = {name: dict(origin=start, capacity=kib * 1024, kind=kind,
                        allocated=0, reserved=0, initializers=0, footprint=0)
             for name, start, kib, kind in BANKS}
    for idx, (key, typ, flags, addr, _, size, *_) in enumerate(headers):
        if not flags & 2 or not size:  # SHF_ALLOC
            continue
        name = table_string(strings, key)
        noload = typ == 8
        load = None
        if not noload:
            contents(idx)
            for seg in info["segments"]:
                delta = addr - int(seg["vma"], 16)
                if 0 <= delta and delta + size <= seg["file_bytes"]:
                    load = int(seg["lma"], 16) + delta
                    break
        bank = region(addr, size)
        reservation = name.startswith((".heap", ".stack", ".reserved_for_stack", "._user_heap_stack"))
        sections[idx] = dict(name=name, address=addr, size=size, load=load, bank=bank,
                             noload=noload, reservation=reservation)
        if mapping:
            entry = mapping["sections"].get(name)
            if (not entry or (addr, size) != (entry["address"], entry["size"])
                    or (load is not None and load != entry["load"])):
                raise ValueError(f"Map disagrees with ELF for {name}")
        if bank in banks:
            banks[bank]["reserved" if reservation else "allocated"] += size
        else:
            warnings.append(f"{name} outside or spanning known memory banks")
        if load is not None and load != addr and region(load, size) in banks:
            banks[region(load, size)]["initializers"] += size
        if name == ".isr_vector" and size >= 8:
            info["initial_sp"], info["reset_vector"] = struct.unpack_from("<II", contents(idx))
    for key, bank in banks.items():
        spans = [(s["address"], s["size"]) for s in sections.values() if s["bank"] == key]
        spans += [(s["load"], s["size"]) for s in sections.values()
                  if s["load"] is not None and s["load"] != s["address"]
                  and region(s["load"], s["size"]) == key]
        # Gaps between ELF sections can include alignment or explicit linker holes.
        used = bank["allocated"] + bank["reserved"] + bank["initializers"]
        span = max(a + n for a, n in spans) - min(a for a, n in spans) if spans else 0
        bank["layout_gaps"] = max(0, span - used)
        bank["footprint"] = used + bank["layout_gaps"]
        bank["utilization_pct"] = 100 * bank["footprint"] / bank["capacity"]
    name_chars = 0
    for strings, entries in symbol_tables(headers, contents):
        for key, addr, size, flags, _, section in entries:
            kind = flags & 15
            if section not in sections or kind not in (0, 1, 2) or not key:
                continue
            name = table_string(strings, key)
            if name.startswith("$"):
                continue
            name_chars += len(name)
            if name_chars > 2 << 20 or len(symbols) >= 65536:
                raise ValueError("Too many ELF symbols or symbol names for a desktop report")
            if kind == 2:
                addr &= ~1  # Thumb function pointer
            sec = sections[section]
            symbols.append(dict(name=name, address=addr, size=size, bank=sec["bank"],
                                section=sec["name"], kind=("label", "object", "function")[kind]))
    if symbols:
        display_chars = 0
        for symbol in symbols:
            symbol["display"] = display(symbol["name"])
            display_chars += len(symbol["display"])
            if display_chars > 8 << 20:
                raise ValueError("ELF display names exceed 8 MiB")
    else:
        warnings.append("No usable symbols. Function attribution unavailable.")
    allocators = sorted({s["name"] for s in symbols if s["name"].lstrip("_").removesuffix("_r")
                         in ("malloc", "calloc", "realloc", "free", "sbrk")})
    external = banks["SDRAM"]
    external["external"] = {
        "placement": bool(external["footprint"]),
        "init_symbols": sorted({x["name"][:128] for x in symbols if x["kind"] == "function"
            and "sdram" in x["name"].lower() and "init" in x["name"].lower()})[:8],
        "timing": "unsupported",
    }
    return dict(elf=info, linker_map=mapping, banks=banks, sections=list(sections.values()),
                symbols=symbols, warnings=warnings, heap=dict(entry_points=allocators,
                live_bytes=None, reason="Allocator ownership and successful returns are not observed."))


def external_profile(rows, masks):
    """Decode optional M32 memory profile observations. Never predict a cache hit."""
    if not rows.get("sdram"):
        return {}
    fields = ("reads", "writes", "read_bytes", "write_bytes", "contiguous",
              "same_line", "line_splits", "boundary", "omitted", "before_refresh")
    info = dict(zip(fields, rows["sdram"][0], strict=True))
    lines = [mask for key,mask in masks.items() if 0xc0000000 <= key < 0xc4000000 and mask]
    info["distinct_lines"] = len(lines)
    info["full_lines"] = lines.count(0xffffffff)
    info["coverage_limited"] = any(row[-1] > 0 for row in rows.get("coverage", ()))
    regs = {0x140:"SDCR1", 0x144:"SDCR2", 0x148:"SDTR1", 0x14c:"SDTR2",
            0x150:"SDCMR", 0x154:"SDRTR"}
    trace, issues = [], []
    partial = False
    for instruction, address, width, value in rows.get("fmc", ()):
        register = regs.get(address - 0x52004000)
        if width != 4 or not register:
            partial = True
            continue
        trace.append(dict(instruction=instruction, register=register, value=value))
        if register == "SDRTR":
            info["count"] = (value >> 1) & 8191
        if register == "SDCMR" and value & 16 and value & 7 == 4:
            info["mode"] = (value >> 9) & 8191
        if register == "SDCR1":
            info["sdcr"] = value & 8191
    if partial or info["omitted"]:
        issues.append("Controller write log incomplete")
    else:
        if info.get("count") == 0:
            issues.append("Refresh count zero at last write")
        if info.get("count", 0) > 857:
            issues.append("COUNT too high even at 110 MHz for SB-6BCN")
        if info.get("mode", 0) & 7:
            issues.append("Bank 1 mode differs from BL1")
    if info["before_refresh"]:
        issues.append("CPU access before an observed refresh count")
    if info["boundary"]:
        issues.append("CPU access crosses the mapped boundary")
    info.update(controller=trace, issues=issues)
    return info


def runtime(report, rows, log, track_memory):
    low, pc, samples = rows["stack"][0]
    top = report["elf"].get("initial_sp")
    valid = bool(samples and top and low <= top and region(low) == region(top - 1) != "unmapped")
    report["stack"] = dict(initial_sp=top, minimum_sp=low if samples else None,
                           peak_pc=pc, samples=samples, observed_depth=top - low if valid else None,
                           method="active SP at translated block ends, lower bound")
    if not valid:
        report["warnings"].append("SP outside initial bank or unavailable")
    report["invalid_accesses"] = [line for line in log.splitlines()
                                  if ("non existing peripheral" in line and "(tag:" not in line)
                                  or "HardFault" in line or "BusFault" in line]
    if not track_memory:
        return
    masks = dict(rows.get("touch", []))
    keys = sorted(masks)
    if "SDRAM" in report["banks"]:
        report["banks"]["SDRAM"].setdefault("external", {}).update(external_profile(rows, masks))

    def observed(start, size):
        end = start + size
        total = 0
        for key in keys[bisect_left(keys, start & ~31):bisect_left(keys, end)]:
            left, right = max(0, start - key), min(32, end - key)
            total += ((masks[key] >> left) & ((1 << (right - left)) - 1)).bit_count()
        return total

    for bank in report["banks"].values():
        bank["cpu_data_bytes"] = observed(bank["origin"], bank["capacity"])
    for item in report["sections"] + report["symbols"]:
        item["cpu_data_bytes"] = observed(item["address"], item["size"])


def summary(report):
    print("Bank          allocated  reserved  init copy  gaps  CPU touched   capacity     span")
    for name, bank in report["banks"].items():
        print(f"{name:12} {bank['allocated']:10} {bank['reserved']:9} {bank['initializers']:10}"
              f" {bank['layout_gaps']:5} {bank.get('cpu_data_bytes', '-'):12}"
              f" {bank['capacity']:10} {bank['utilization_pct']:7.2f}%")
    for symbol in sorted(report["symbols"], key=lambda item: -item["size"])[:8]:
        print(f"{symbol['size']:7} B  {symbol['bank']:11} {symbol.get('display', symbol['name'])}")
    if "stack" in report:
        print("Observed stack depth (lower bound)", report["stack"]["observed_depth"], "bytes")
        print("Invalid access diagnostics", len(report["invalid_accesses"]))
    print("Heap entry points", report["heap"]["entry_points"], "(live bytes unknown)")
    for warning in report["warnings"]:
        print("Warning", warning)
