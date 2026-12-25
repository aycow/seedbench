"""Passive end-of-run monitor queries. Only read non-destructive registers."""
from dataclasses import dataclass
import re


@dataclass(frozen=True)
class Monitor:
    name: str
    queries: dict


def commands(monitors):
    return [command for m in monitors for command in
            [f'echo "snapshot-{m.name}"', *m.queries.values(), 'echo "end-snapshot"']]


def snapshots(log, monitors):
    result = {}
    for m in monitors:
        _, start, tail = log.partition(f"snapshot-{m.name}\n")
        text, end, _ = tail.partition("end-snapshot")
        values = [int(v, 16) for v in re.findall(r"(?mi)^0x[0-9a-f]+", text)]
        if not start or not end or len(values) != len(m.queries):
            raise ValueError(f"Incomplete {m.name} monitor snapshot")
        result[m.name] = dict(zip(m.queries, values))
    return result


MONITORS = [
    Monitor("clock", dict(core_hz="dwt Frequency", mips="cpu PerformanceInMips",
                          pll_source="rcc ReadDoubleWord 40", pll3="kernel ReadDoubleWord 0",
                          sai_selector="kernel ReadDoubleWord 16")),
    Monitor("sai", dict(slots="sai Slots", slot_hz="sai SlotRate", underruns="sai Underruns",
                        overruns="sai Overruns", gcr="sai ReadDoubleWord 0",
                        **{f"{block}_{key}": f"sai ReadDoubleWord {offset + i * 4}"
                           for block, offset in (("a", 4), ("b", 36))
                           for i, key in enumerate(("cr1", "cr2", "frame", "slot", "imr", "sr"))})),
    Monitor("dma", dict(tx_length="dma1 ConfiguredLength 0", rx_length="dma1 ConfiguredLength 1",
                        tx_errors="dma1 TransferErrors 0", rx_errors="dma1 TransferErrors 1",
                        tx_words="dma1 Transfers 0", rx_words="dma1 Transfers 1",
                        tx_wraps="dma1 Wraps 0", rx_wraps="dma1 Wraps 1",
                        lisr="dma1 ReadDoubleWord 0", hisr="dma1 ReadDoubleWord 4",
                        **{f"s{stream}_{key}": f"dma1 ReadDoubleWord {16 + stream * 24 + i * 4}"
                           for stream in range(8) for i, key in enumerate(("cr", "ndtr", "par", "m0ar"))})),
    Monitor("dmamux", {f"c{channel}cr": f"dmamux ReadDoubleWord {4 * channel}"
                        for channel in range(16)}),
]


# IDs shared with WatchAudio. Additional peripherals can register new line IDs.
LINES = {0: "sai.tx", 1: "sai.rx", 2: "sai.irq",
         **{10+i: f"dmamux.ch{i}" for i in range(8)},
         **{20+i: f"dma1.stream{i}.irq" for i in range(8)}}
VECTORS = {0: "unknown", 3: "HardFault", 15: "SysTick", 103: "SAI1",
           **{irq+16: f"DMA1_Stream{i}" for i, irq in enumerate((*range(11, 18), 47))}}


def frequency(count, first, last):
    return (count - 1) * 1e9 / (last - first) if count > 1 and last > first else None


def activity(rows, elapsed_ns):
    signals = {LINES[key]: dict(assertions=n, first_ns=first if n else None,
                                last_ns=last if n else None, active_hz=frequency(n, first, last))
               for key, n, first, last in rows["signal"]}
    timeline, stack, interrupts = [], [], {}
    unmatched = 0
    for tag, count, ns, *args in rows["timeline"]:
        event = dict(instruction=count, virtual_ns=ns)
        if tag == "interrupt":
            vector, entering = args
            if entering:
                stack.append((vector, count))
                name = VECTORS.get(vector, f"vector_{vector}")
                stats = interrupts.setdefault(vector, dict(
                    name=name, vector=vector, external_irq=vector-16 if vector >= 16 else None,
                    entries=0, exits=0, first_ns=ns, inclusive_instructions=0))
                stats["entries"] += 1
                stats["last_ns"] = ns
            elif stack:
                vector, start = stack.pop()
                stats = interrupts[vector]
                stats["exits"] += 1
                stats["inclusive_instructions"] += count - start
            else:
                unmatched += 1
                timeline.append(dict(**event, event="unmatched_exit"))
                continue
            event.update(event="irq_enter" if entering else "irq_exit",
                         vector=vector, name=stats["name"])
        elif tag == "line":
            key, high = args
            event.update(event="assert" if high else "deassert", name=LINES[key])
        else:
            event.update(event=f"callback_{tag}")
            if args:
                event["frames"] = args[0]
        timeline.append(event)
    for stats in interrupts.values():
        stats["active_hz"] = frequency(stats["entries"], stats["first_ns"], stats["last_ns"])
        stats["whole_run_hz"] = stats["entries"] * 1e9 / elapsed_ns if elapsed_ns else None
    return dict(signals=signals, interrupts=list(interrupts.values()), timeline=timeline,
                open_interrupts=len(stack), unmatched_exits=unmatched)


def summary(devices, activity):
    dma, mux = devices["dma"], devices["dmamux"]
    for i, direction in enumerate(("tx", "rx")):
        pulses = activity["signals"][f"sai.{direction}"]["assertions"]
        routed = activity["signals"][f"dmamux.ch{i}"]["assertions"]
        print(f"SAI {direction.upper()} {pulses} requests, MUX{i} ID {mux[f'c{i}cr'] & 127}"
              f" forwarded {routed}, DMA{i} {dma[direction+'_words']} words,"
              f" {dma[direction+'_wraps']} wraps, {dma[direction+'_errors']} errors")
    for irq in activity["interrupts"]:
        hz = irq["active_hz"]
        rate = f"{hz:.2f} Hz active" if hz is not None else "insufficient intervals"
        print(f"{irq['name']} vector {irq['vector']}, {irq['entries']} entries,"
              f" {irq['exits']} exits, {rate}")

