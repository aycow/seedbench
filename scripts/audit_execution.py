"""Read back the loaded image and compare a separate PC trace with the Thumb loop."""
from collections import Counter
import re
import tempfile
from pathlib import Path

from build import ROOT, output
from check_profiles import check
from run import OUT, artifact, execute, SYMBOLS
from profiling import memory


def audit(variant, expected_cost):
    elf = artifact(variant)
    raw = elf.with_suffix(".bin").read_bytes()
    layout = memory.analyze(elf, elf.with_suffix(".map"))
    listing = output("arm-none-eabi-size", "-A", elf)
    sections = {name: (int(addr), int(size)) for name, size, addr in
                re.findall(r"(?m)^(\.\S+)\s+(\d+)\s+(\d+)$", listing)}
    for section in layout["sections"]:
        check(sections[section["name"]] == (section["address"], section["size"]), "Section")
    check(layout["banks"]["FLASH"]["footprint"] == len(raw), "Flash span")
    ram = sum(sections[key][1] for key in (".data", ".bss", ".sram1_bss", ".backup_sram"))
    check(sum(b["allocated"] for b in layout["banks"].values() if b["kind"] == "ram") == ram,
          "Static RAM")
    # Use GNU nm's start and size independently of the Python ELF parser.
    table = output("arm-none-eabi-nm", "-S", elf)
    addr, size = next((int(t[0], 16), int(t[1], 16)) for line in table.splitlines()
                      if len(t := line.split()) == 4 and t[-1] == SYMBOLS["process"])
    for suffix in ("before", "after"):
        (OUT / f"flash-{suffix}.raw").write_bytes(b"")
    with tempfile.TemporaryDirectory(dir=OUT) as tmp:
        pcfile = Path(tmp) / "cpu.trace"
        trace = execute("execution-" + variant, [
            f"$elf=@{elf.relative_to(ROOT).as_posix()}", "include @platforms/reset.resc",
            "include @scripts/Audit.cs",
            f"sysbus ReadImage 0x08000000 {len(raw)} @out/flash-before.raw",
            'emulation RunFor "0.180"', "cpu ExecutedInstructions",
            f'cpu CreateExecutionTracingSynchronous "audit" "{pcfile.as_posix()}" PC',
            'emulation RunFor "0.010"', "cpu DisableExecutionTracing", "cpu ExecutedInstructions",
            f"sysbus ReadImage 0x08000000 {len(raw)} @out/flash-after.raw",
            "fmc Ready", "dwt Frequency", "sai Slots", "fmc ReadDoubleWord 320",
            "fmc ReadDoubleWord 340"])
        pcs = [int(line, 16) for line in pcfile.read_text(encoding="utf-8-sig").splitlines()]
    before, after, clock, slots, sdcr, refresh = [
        int(n, 16) for n in re.findall(r"(?mi)^0x[0-9a-f]+", trace)]
    # 9 columns x 13 rows x 4 banks x 32-bit bus. Refresh count in bits 13:1.
    check(sdcr & 0x7f == 0x69 and (refresh >> 1) & 0x1fff == 0x81a-20,
          f"FMC geometry {sdcr:#x} or refresh {refresh:#x}")
    check(clock == 400_000_000 and slots > 2000 and "True" in trace, "Startup")
    check(before > 30_000_000 and after - before == len(pcs), "PC trace length")
    check(all(0x08000000 <= pc < 0x08000000 + len(raw) for pc in pcs), "Unexpected PC")
    for suffix in ("before", "after"):
        check((OUT / f"flash-{suffix}.raw").read_bytes() == raw, "Flash bytes differ")
    histogram = Counter(pc for pc in pcs if addr <= pc < addr + size)
    check(histogram[addr] == 10 and sum(histogram.values()) == 10 * expected_cost, "Process")
    print(variant, len(raw), "unchanged flash bytes,", len(pcs), "PCs,",
          histogram[addr], "callbacks,", sum(histogram.values()), "callback instructions")


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    audit("passthrough", 394)
    audit("half", 587)


