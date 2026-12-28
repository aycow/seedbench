# What still needs hardware or more evidence

| Environment or capability | Status |
|---|---|
| Windows 11 x64 | Target platform for the native desktop and local evaluation packages. Individual graphics drivers, enterprise policy and installation paths can affect startup. |
| Other Windows builds and Windows on ARM | Unverified |
| Linux x86-64 | Source and headless test paths exist. Full GUI and package qualification remain unverified. |
| macOS | Unverified |
| File-based processing | Supported within [covered formats](peripherals.md) |
| Physical audio | Experimental Windows playback and monitoring. Analog fidelity and physical round-trip latency remain unverified. |
| Buffered streaming | Experimental. Scheduling and startup gaps remain possible. |
| Performance model | [Tested on selected Seed3 callbacks](../development/timing-model.md#seed3-hardware-validation). Incomplete samples, cache assumptions and contention can change conclusions. |
| Complete peripheral, USB and bootloader behavior | Unsupported |
| Standalone compiler or physical programmer | Outside the application |

Use the emulator to choose what to test on real hardware. A match on a sample file cannot demonstrate electrical correctness, clock accuracy, underrun-free operation or compatibility with unrelated firmware. An analysis warning can indicate insufficient data. It does not necessarily indicate a firmware defect.

Keep firmware, reports and project files local unless you have reviewed their contents and rights. The app runs with your user's permissions. Use trusted artifacts and a separate disposable environment when isolation is needed.

[Known board profiles](boards.md) · [Historical results](firmware.md) · [Troubleshooting](../getting-started/troubleshooting.md)
