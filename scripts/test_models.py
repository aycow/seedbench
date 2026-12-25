"""Register-level tests in a real Renode machine with its CPU halted."""
import re
from run import OUT, STATE, STATS, boot, execute, verify_audio, wav

PLATFORM = [
    "include @peripherals/Startup.cs",
    "include @peripherals/H7Sai.cs",
    "include @peripherals/H7StreamDma.cs", "include @audio/Pcm3060.cs", "mach create",
    "machine LoadPlatformDescription @platforms/seed2-dfm.repl",
    "cpu IsHalted true",
]


def register_values(log):
    # Renode can print a lifecycle message partway through a monitor response.
    log = re.sub(r"(?m)^(0(?:x[0-9a-fA-F]*)?)\[\d\d:\d\d:\d\d\.\d+\] "
                 r"\[INFO\] machine-\d+: Machine (?:paused|resumed)\.\r?\n"
                 r"(?=x?[0-9a-fA-F]+\r?$)", r"\1", log)
    return [int(s, 16) for s in re.findall(r"(?m)^0x[0-9a-fA-F]+(?=\r?$)", log)]


def check(name, commands, expected):
    values = register_values(execute(name, PLATFORM + commands))
    if values != expected:
        raise AssertionError(f"{name}: got {values}, expected {expected}")
    print(f"PASS {name} ({len(values)} observations)")


def sai():
    check("sai", [
        "sysbus WriteDoubleWord 0x580244f0 0x400000",
        "sysbus WriteDoubleWord 0x58024428 0x600042",
        "sysbus WriteDoubleWord 0x58024400 0x10010001",
        "sysbus WriteDoubleWord 0x58024440 0x1f031f26",
        "sysbus WriteDoubleWord 0x58024450 2",
        "sai WriteDoubleWord 12 0x31f3f", "sai WriteDoubleWord 16 0xffff0180",
        "sai WriteDoubleWord 44 0x31f3f", "sai WriteDoubleWord 48 0xffff0180",
        "sai WriteDoubleWord 36 0x4106c3", 'emulation RunFor "0.001"', "sai Slots",
        "sai WriteDoubleWord 4 0x4102c0", "sai SlotRate",
        'emulation RunFor "0.001"', "sai Slots", "sai ReadDoubleWord 24",
        "sai ReadDoubleWord 56", "sai WriteDoubleWord 4 0x4002c0",
        "sai WriteDoubleWord 28 1", "sai WriteDoubleWord 60 1",
        "sai WriteDoubleWord 40 8", 'emulation RunFor "0.001"', "sai Slots",
        "sai ReadDoubleWord 24", "sai ReadDoubleWord 56",
        "sai WriteDoubleWord 32 0x123456", "sai ReadDoubleWord 24",
        "sai WriteDoubleWord 8 1", "sai ReadDoubleWord 24",
        "sai WriteDoubleWord 16 0x30040", "sai WriteDoubleWord 4 0x4102c0",
        "sai SlotRate", "sai ReadDoubleWord 24",
    ], [0, 96029, 96, 9, 0x50009, 96, 8, 0, 0x10000, 0x10008, 0, 0x1000c])


def dma():
    commands = [
        "sysbus WriteDoubleWord 0x580244d8 1",
        "dmamux WriteDoubleWord 0 87",
        "sysbus WriteDoubleWord 0x30000000 0x44332211",
        "dma1 WriteDoubleWord 20 4", "dma1 WriteDoubleWord 24 0x30000010",
        "dma1 WriteDoubleWord 28 0x30000000",
        # Byte M2P, both addresses increment, circular, only TCIE.
        "dma1 WriteDoubleWord 16 0x751", "dmamux RequestTransfer 88",
        "dma1 ReadDoubleWord 20", "sysbus ReadDoubleWord 0x30000010",
    ]
    expected = [4, 0]
    beat = "dmamux RequestTransfer 87"
    for _ in range(10):
        commands += [beat, beat, "dma1 ReadDoubleWord 20", "dma1 ReadDoubleWord 0",
                     "dma1 InterruptMask", "dma1 WriteDoubleWord 8 16",
                     "dma1 ReadDoubleWord 0", beat, beat, "dma1 ReadDoubleWord 20",
                     "dma1 ReadDoubleWord 0", "dma1 InterruptMask",
                     "dma1 WriteDoubleWord 8 32", "dma1 InterruptMask"]
        expected += [2, 16, 0, 0, 4, 32, 1, 0]
    commands += [
        "dma1 Wraps 0", "sysbus ReadDoubleWord 0x30000010",
        # Halfword P2M, peripheral address fixed. Both HTIE and TCIE.
        "dmamux WriteDoubleWord 4 88", "dma1 WriteDoubleWord 44 2",
        "dma1 WriteDoubleWord 48 0x30000010", "dma1 WriteDoubleWord 52 0x30000020",
        "dma1 WriteDoubleWord 40 0x2c19", "dmamux RequestTransfer 88",
        "dma1 ReadDoubleWord 0", "dma1 InterruptMask", "dma1 WriteDoubleWord 8 0x400",
        "dma1 InterruptMask", "dmamux RequestTransfer 88", "dma1 ReadDoubleWord 0",
        "sysbus ReadDoubleWord 0x30000020", "dma1 ReadDoubleWord 44",
    ]
    expected += [10, 0x44332211, 0x400, 2, 0, 0x800, 0x22112211, 0]
    check("dma", commands, expected)
    # Unequal widths in direct mode. Clearing TEIF must preserve the diagnostic count.
    check("dma-error", [
        "sysbus WriteDoubleWord 0x580244d8 1", "dmamux WriteDoubleWord 0 87",
        "dma1 WriteDoubleWord 20 4", "dma1 WriteDoubleWord 16 0x845", beat,
        "dma1 ReadDoubleWord 0", "dma1 InterruptMask", "dma1 WriteDoubleWord 8 8",
        "dma1 ReadDoubleWord 0", "dma1 InterruptMask", "dma1 TransferErrors 0",
        "dma1 Transfers 0",
    ], [8, 1, 0, 0, 1, 0])


def audit_registers():
    # Deliberately run without the FMC sequence first. Mapped SDRAM is always accessible.
    OUT.mkdir(exist_ok=True)
    (OUT / "order.raw").write_bytes(wav.PAIR.pack(1, 2) + wav.PAIR.pack(3, 4))
    dac = OUT / "order-dac.raw"
    dac.write_bytes(b"")
    check("audit-registers", [
        "sysbus WriteDoubleWord 0x580244d4 0x1000",
        "fmc WriteDoubleWord 340 0x100c", "fmc WriteDoubleWord 336 0x14", "fmc Stage",
        "sysbus WriteDoubleWord 0xc0000000 0x1357", "sysbus WriteDoubleWord 0xc2000000 0x2468",
        "sysbus WriteDoubleWord 0xc3fffffc 0xabcdef", "sysbus ReadDoubleWord 0xc0000000",
        "sysbus ReadDoubleWord 0xc2000000", "sysbus ReadDoubleWord 0xc3fffffc",
        "fmc WriteDoubleWord 336 0x11", "fmc WriteDoubleWord 336 0x13", "fmc Stage",
        "fmc WriteDoubleWord 336 0x11", "fmc WriteDoubleWord 336 0x12",
        "fmc WriteDoubleWord 336 0x73", "fmc WriteDoubleWord 336 0x14", "fmc Stage",
        # Wrong PLL source, then 16-bit slots, both must reject clock enable.
        "sysbus WriteDoubleWord 0x580244f0 0x400000", "sysbus WriteDoubleWord 0x58024428 0x600042",
        "sysbus WriteDoubleWord 0x58024400 0x10010001", "sysbus WriteDoubleWord 0x58024440 0x1f031f26",
        "sai WriteDoubleWord 12 0x31f3f", "sai WriteDoubleWord 16 0xffff0180",
        "sai WriteDoubleWord 4 0x4102c0", "sai SlotRate", "sai ReadDoubleWord 24",
        "sai WriteDoubleWord 4 0x4002c0", "sai WriteDoubleWord 28 4", "sai ReadDoubleWord 24",
        "sysbus WriteDoubleWord 0x58024450 2", "sai WriteDoubleWord 16 0xffff0140",
        "sai WriteDoubleWord 4 0x4102c0", 'emulation RunFor "0.001"', "sai Slots",
        "sai.codec Open @out/order.raw 2", "sai.codec Adc 1", "sai.codec Adc 0",
        "sai.codec Adc 1", "sai.codec Adc 0",
        # Independent one-way checks prevent matching RX/TX swaps from cancelling.
        "sai.codec Open @out/order.raw 2", "sai WriteDoubleWord 4 0x4002c0",
        "sai WriteDoubleWord 16 0xffff0180", "sai WriteDoubleWord 44 0x31f3f",
        "sai WriteDoubleWord 48 0xffff0180", "sai WriteDoubleWord 36 0x4106c3",
        "sai WriteDoubleWord 32 0x7fff00", "sai WriteDoubleWord 32 0x800000",
        "sai WriteDoubleWord 32 0x123400", "sai WriteDoubleWord 32 0xfffe00",
        "sai WriteDoubleWord 4 0x4102c0", 'emulation RunFor "0.000042"', "sai Slots",
        "sai ReadDoubleWord 64", "sai ReadDoubleWord 64", "sai ReadDoubleWord 64",
        "sai ReadDoubleWord 64", "sai.codec Save @out/order-dac.raw",
        # Reject unsupported bursts and ensure no transfer occurs.
        "sysbus WriteDoubleWord 0x580244d8 1", "dmamux WriteDoubleWord 0 87",
        "dma1 WriteDoubleWord 20 8", "dma1 WriteDoubleWord 16 0x200045",
        "dmamux RequestTransfer 87", "dma1 TransferErrors 0", "dma1 Transfers 0",
    ], [0, 0x1357, 0x2468, 0xabcdef, 0, 4, 0, 12, 8, 0, 512, 256, 1024, 768,
        4, 256, 512, 768, 1024, 1, 0])
    if dac.read_bytes() != wav.PAIR.pack(32767, -32768) + wav.PAIR.pack(0x1234, -2):
        raise AssertionError("TX slot order or signed conversion")


def stalled_tx():
    trace = execute("stalled-tx", boot() + [
        "sai TxRequest Disconnect", 'emulation RunFor "0.17"'
    ] + STATS + STATE)
    try:
        verify_audio(trace)
    except ValueError as error:
        if not re.search(r"POLL PC=0x[0-9A-F]+ read 0x40015818=.*History: .*0x40015804", str(error)):
            raise
        print("PASS disconnected TX blocked at SAI1_ASR with MMIO history")
    else:
        raise AssertionError("Firmware advanced with no TX request line")


if __name__ == "__main__":
    sai()
    dma()
    audit_registers()
    stalled_tx()
