"""Join Renode translated blocks and observed call edges to ELF function ranges."""
from bisect import bisect_right
from collections import Counter
import re
import subprocess
import sys

_TOOL = (sys.daisy_runtime / "binutils/arm-none-eabi-objdump.exe"
         if hasattr(sys, "daisy_runtime") else "arm-none-eabi-objdump")


def functions(memory):
    # Pick a single representative of aliases. Keep all symbols in the memory report.
    result = {}
    for item in memory["symbols"]:
        if item["kind"] == "function":
            addr = item["address"]
            if addr not in result or result[addr]["size"] < item["size"]:
                result[addr] = item
    return result


def callback_layout(symbol):
    # C++ signatures from c++filt. This is an attribution hint, never an
    # execution condition. Preserve ambiguity instead of guessing a target.
    display = symbol.get("display", "")
    if display.endswith(("(float const*, float*, unsigned int)", "(float*, float*, unsigned int)")):
        return "interleaved"
    if display.endswith(("(float const* const*, float**, unsigned int)", "(float**, float**, unsigned int)")):
        return "planar"
    return None


def callback_address(symbols, name):
    if name is None:
        candidates = [addr for addr, sym in symbols.items() if callback_layout(sym)]
        return candidates[0] if len(candidates) == 1 else 0
    if name.startswith("0x"):
        return int(name, 16) & ~1
    matches = [addr for addr, s in symbols.items()
               if name in (s["name"], s.get("display", "").split("(")[0])]
    if len(matches) > 1:
        raise ValueError("Ambiguous callback. Supply the mangled name or a hexadecimal address.")
    if not matches and name != "Process":
        raise ValueError(f"Callback {name} missing from symbol table")
    return matches[0] if matches else 0


def disassembly(elf):
    if hasattr(sys,"daisy_runtime"):
        # GNU Arm 10 accepts only ANSI filenames on Windows. Pass an ASCII
        # basename in a private working directory, never the original path.
        import tempfile,shutil
        from pathlib import Path
        with tempfile.TemporaryDirectory(dir=sys.daisy_root) as folder:
            shutil.copyfile(elf,Path(folder)/"input.elf")
            text=subprocess.check_output([_TOOL,"-d","input.elf"],cwd=folder,text=True,errors="replace")
    else:
        text = subprocess.check_output([_TOOL, "-d", elf], text=True, errors="replace")
    instructions = []
    for line in text.splitlines():
        fields = line.split("\t")
        if len(fields) >= 3 and re.fullmatch(r"\s*[0-9a-f]+:", fields[0]):
            instructions.append((int(fields[0][:-1], 16), fields[2].strip()))
    return instructions


def analyze(elf, symbols, rows, callback):
    executed, total, elapsed = rows["cpu"][0]
    starts = sorted(symbols)

    def find(pc):
        index = bisect_right(starts, pc) - 1
        if index >= 0:
            start = starts[index]
            if pc < start + max(1, symbols[start]["size"]):
                return start
        return None

    def label(address):
        if address is None:
            return "[unattributed]"
        s = symbols[address]
        return s.get("display", s["name"])

    costs = Counter()
    visits = Counter()
    for pc, hits, instructions in rows["block"]:
        key = find(pc)
        costs[key] += instructions
        if key == pc:
            visits[key] += hits
    if sum(costs.values()) != total:
        raise ValueError("Incomplete block histogram")
    code = disassembly(elf)
    indices = {addr: i for i, (addr, _) in enumerate(code)}
    calls, edges = Counter(), []
    for pc, length, callee, hits in rows["edge"]:
        if pc not in indices or not length:
            continue
        end = indices[pc] + length - 1
        if end >= len(code) or code[end][1] not in ("bl", "blx", "bl.w"):
            continue
        site = code[end][0]
        edges.append(dict(site=site, caller=label(find(site)), callee=label(callee),
                          target=callee, calls=hits))
        calls[callee] += hits
    hotspots = [dict(address=key, name=label(key), instructions=cost,
                     entry_visits=visits[key], calls=calls[key],
                     percent=100 * cost / total if total else 0)
                for key, cost in costs.most_common()]
    layout = callback_layout(symbols.get(callback, {}))
    samples = []
    for tag, count, ns, *args in rows["callbacks"]:
        if tag == "enter":
            samples.append(dict(start_instruction=count, start_ns=ns, frames=args[0],
                                instructions=None))
            if layout == "interleaved":
                # libDaisy stereo interleaved callbacks receive a count of
                # scalar samples. Store the raw third argument as well.
                samples[-1].update(sample_count=args[0], frames=args[0]/2)
        elif samples and samples[-1]["instructions"] is None:
            samples[-1].update(end_ns=ns, instructions=count - samples[-1]["start_instruction"])
    return dict(executed_instructions=executed, block_instructions=total,
                counter_delta=executed - total, virtual_ns=elapsed, functions=hotspots,
                calls=sorted(edges, key=lambda e: -e["calls"]), callback_address=callback or None,
                callback_layout=layout, callbacks=samples)


def summary(cpu):
    print(f"ARM instructions {cpu['executed_instructions']:,}, block sum {cpu['block_instructions']:,}")
    print("    share    instructions   BL/BLX calls   function")
    for f in cpu["functions"][:10]:
        print(f"{f['percent']:8.2f}% {f['instructions']:15,} {f['calls']:14,}   {f['name']}")
    if cpu["counter_delta"]:
        print("Warning: CPU and translated-block counts differ by", cpu["counter_delta"])
    if not cpu["callback_address"]:
        print("No audio callback symbol selected")
