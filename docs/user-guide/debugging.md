# Debug a stalled or silent program

![Debug workspace showing control levels, registers and interrupt activity](../images/debug.webp)

Start with the last operation. **Debug** shows commanded GPIO and ADC inputs, sampled indicators and the last stream or render. A blank output means no observation is available. Inspect the last program counter, instruction count and receive/transmit counters, then open **Faults & diagnostics**.

For a register snapshot, stop execution and use **Performance → Instruction profile → Capture instruction profile**. Return to Debug. Search for **SAI**, **DMA**, **DMAMUX** or **clock** and enable **Include zero registers** if a value is missing. The IRQ timeline uses virtual time from that profile. Its reset inputs can differ from the previous interactive session.

| Observation | Next check |
|---|---|
| Instructions advance but no audio slots | Check firmware initialization, board revision and waits for an unsupported USB or external device. |
| RX progresses but output is silent | Check TX words, DMA direction and request selection. Try the passthrough example with the same source. |
| No visible response to a control | Compare the assigned ADC or GPIO pin with the firmware. Check active polarity, debounce and whether the output changes faster than sampling. |
| Worker disconnected | Save available evidence, choose Reconnect and try a known example before reopening the project. |

Use **Performance → Execution → Function share** to compare flat function totals. For a call hierarchy, use the separate **Instruction profile → Flame graph**. The hex viewer belongs to the optional Tauri client.

For a program that intentionally leaves audio idle, try the [headless polling diagnostic](../../examples/diagnostic/README.md). It verifies ADC and GPIO without waiting for audio.

This workspace provides observations and a bounded profile. It is not an interactive source-level debugger. Keep logs with personal paths, firmware and symbols private.
