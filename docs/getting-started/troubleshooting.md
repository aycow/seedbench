# Troubleshooting

If you have [built the examples](../development/building.md#build-the-examples), start with **controls** and the default input. If that works, change one item at a time. Save a copy of your project before making changes.

| Symptom | What to check |
|---|---|
| The build cannot find Make, Rust or an SDK tool | Check the [toolchain prerequisites](../development/building.md#prerequisites) in the same PowerShell session. Launch from the checkout root. |
| Window fails to open | Build and start from the same checkout with `python scripts/desktop.py run`. Check for a working DX12 or Vulkan driver. Private Windows builds can also write `%LOCALAPPDATA%\SeedBench\graphics-error.log`. Keep normal security protections enabled. |
| Renode startup failed | Distinguish child termination from a connection timeout. Record the startup stage, exit code if present and elapsed time. Review diagnostics and redact private details before sharing. Let startup activity settle and retry **Run** once. Keep Windows protections enabled. Report repeated faults with the board and example name. |
| Developer tests fail to open a dynamic library | Extract the source into a short ASCII directory and run setup there. Keep the original checkout and Windows profile. This can occur even when the ARM build works. |
| Worker disconnects | Choose **Reconnect** when offered. If it repeats, close the app, preserve your projects and check that the source files and local dependencies are intact. Check that user data and temporary storage are writable. |
| Empty Workbench or missing example | The base bootstrap skips firmware builds. [Prepare libDaisy](../development/building.md#build-the-examples), build the examples and restart, or [load your own ELF](loading-firmware.md). |
| Missing ELF or WAV | Restore the sibling file with its original name and content. For a changed build, explicitly load the replacement ELF and save separately. |
| Unsupported layout | Use an ARM executable with the expected vector table and [link addresses](../compatibility/firmware.md). Binary dumps and the bootloader itself are unsupported. |
| Program waits at startup | Check the board revision, clock and external memory setup, SDRAM initialization and peripherals used by the program. USB host enumeration will never arrive. Inspect the last PC and IRQ state in Debug. |
| Wrong control response | Stop, verify the selected board, check digital versus ADC labels, active levels and all three encoder leads. A held switch may need several emulated callbacks. |
| Silence | Check the selected device and input channel in Audio setup. Use **Render** and inspect the processed waveform. Check mute, gain, encoder and input format. For GPIO-only programs inspect Debug instead. |
| **Check I/O** or gaps | Inspect Diagnostics for overruns and underruns. Stop simultaneous analysis, increase buffering or switch to offline rendering. Preserve error counters in bug reports. |
| No symbol or callback | Keep an unstripped ELF. Inlining, different callback signatures and short windows affect attribution. A missing timing estimate does not mean zero cost. |
| Trace storage exhausted | Use a [bounded capture](../user-guide/performance.md#if-a-trace-fills-up). Check that any retained report matches the capture you wanted. |
| Slow analysis | Cancel, choose Quick and rerun while stopped. Detailed capture adds instrumentation and disk traffic. Ensure adequate free space. Treat model results as hypotheses. |
| Missing graph or stale result | Compare the captured firmware, input and controls with the current project. Reopen the saved analysis or capture again. A report alone cannot reconstruct the full trace. |

When [reporting an issue](../../CONTRIBUTING.md), provide the version and exact steps. Redact personal paths and identifiers. Keep firmware, recordings and analysis traces private.
