"""Read-only bus verification after the upstream Ram test's compare loop."""

import json, re, sys
from catalog import ROOT, OUT, image

sys.path[:0] = [str(ROOT), str(ROOT / "scripts")]
from run import execute, output


def verify(board):
    elf = image("D01")
    symbols = output("arm-none-eabi-nm", "-S", elf)
    match = re.search(r"^([0-9a-f]+) ([0-9a-f]+) b .*test_buff$", symbols, re.M)
    base, size = [int(v, 16) for v in match.groups()]
    assert (base, size) == (0xC0000000, 4 * 1024 * 1024)
    # The later audio callback overwrites 301 blocks of 8 words at the front.
    indices = [4096, 8191, 16384, 32767, 65536, 131071, 262144, 524287, 786431, 1048575]
    reset = "seed3" if board == "seed3" else "reset"
    commands = [
        "$elf=@out/compat/D01/upstream.elf",
        f"include @platforms/{reset}.resc",
        'emulation RunFor "0.320"',
        'echo "PATTERN_BEGIN"',
    ]
    commands.extend(f"sysbus ReadDoubleWord {base+4*n:#x}" for n in indices)
    commands.append('echo "PATTERN_END"')
    log = execute("compat/D01/" + board + "/verify", commands, timeout=100)
    text = log.split("PATTERN_BEGIN")[-1].split("PATTERN_END")[0]
    actual = [int(x, 16) for x in re.findall(r"^0x[0-9a-fA-F]+", text, re.M)]
    result = dict(base=hex(base), bytes=size, indices=indices, values=actual)
    (OUT / "D01" / board / "pattern.json").write_text(json.dumps(result))
    assert actual == indices, result
    print(board, "PASS", actual)


if __name__ == "__main__":
    for name in ("seed3", "seed2-dfm"):
        verify(name)
