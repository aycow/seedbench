# ![](assets/branding/seedbench-32.png) SeedBench

**Develop, emulate and analyze Daisy Seed firmware on your computer.**

Run compiled ARM firmware in Renode, wire virtual controls and send a stereo WAV through your own audio callback. No physical board required.

[![Download for Windows](assets/branding/download-windows.svg)](https://github.com/aycow/seedbench/releases/download/v0.1.0-alpha.2/SeedBench-0.1.0-alpha.2-Setup-x64.exe)

**Windows 11 x64 · Free and open source · Experimental alpha**

![SeedBench Workbench with a wired Daisy Seed3, Gain knob, expression pedal, encoder, switches and Signal LED](docs/images/hero.webp)

This unsigned installer needs internet access to download and verify dependencies automatically. Live instrument monitoring is experimental. [Installation and runtime terms](docs/getting-started/windows.md) · [Release notes and checksums](https://github.com/aycow/seedbench/releases/tag/v0.1.0-alpha.2)

[Build from source](docs/development/building.md) · [First project](docs/getting-started/first-project.md) · [Examples](examples/README.md) · [Compatibility](docs/compatibility/firmware.md) · [Contributing](CONTRIBUTING.md)

## Run your first project

SeedBench is an independent, open-source workbench for the Electrosmith Daisy Seed. The native desktop runs your ELF on a virtual Seed3 or Seed2 DFM. The firmware reads the controls, runs the audio callback and drives the indicators.

With the Windows installer, launch SeedBench and select **Explore Gain & Bypass**. Continue to [Watch the LED respond](#watch-the-led-respond).

### Build it yourself

Start in a short, writable Windows checkout. Install [the prerequisites](docs/development/building.md#prerequisites) including Python 3.14 x64, Rust for MSVC, Visual Studio C++ Build Tools, the Windows SDK, Git and GNU Make.

**For the wired demo**, first [supply the pinned libDaisy checkout](docs/development/building.md#build-the-examples) and its six submodules under their own terms. Then run these commands from the repository root.

~~~powershell
python scripts/bootstrap.py --examples
python scripts/desktop.py build
python scripts/desktop.py run
~~~

Bootstrap downloads Renode, the Arm toolchain and Python and Rust dependencies. It compiles eight examples locally. The source release includes no firmware images or Windows installer.

### Watch the LED respond

1. Open **Gain & Bypass** in the installer build or **controls** in the source build. Keep Expression at full, Bypass off and Mute released.
2. Press **F5** and wait for the **Signal** LED on D5. In **Interact** mode, drag Gain to zero, then raise it. The LED turns off and back on. **F7** and **F8** set the two extremes.
3. Toggle **Bypass** and check the onboard LED. Press **F6** to stop. In **Audio**, choose **Render** to compare the input with the firmware output.

[Follow the walkthrough](docs/getting-started/first-project.md) or try [SDRAM delay, a biquad filter or room ambience](examples/README.md).

### Bring your own firmware

In the installed app, choose **Load ELF**. To build from source without the examples, use the same commands with `python scripts/bootstrap.py` in the first step to skip the example SDK and firmware builds. Select the board, choose **Load ELF** and [wire the pins](docs/user-guide/virtual-hardware.md) your program reads. Supported firmware needs no SeedBench-specific library.

Use a trusted, little-endian 32-bit ARM ELF. Internal flash is the simplest route. Stock SRAM and QSPI applications use a modeled bootloader handoff. [Check image layouts](docs/getting-started/loading-firmware.md) and [peripheral support](docs/compatibility/peripherals.md) before diagnosing your code.

## Explore the workbench

[Place and connect parts](docs/user-guide/workbench.md), [record a control sequence](docs/user-guide/project-files.md) and replay it against a new firmware build. Use the same input for each comparison.

| [Audio](docs/user-guide/audio.md) | [Performance](docs/user-guide/performance.md) |
|---|---|
| ![Stereo input and processed output in Audio](docs/images/audio.webp) | ![Experimental demand gauge and evidence status in Performance](docs/images/performance.webp) |
| Render stereo WAV files. Compare waveforms, spectra and levels, then export the result. | Capture an execution, rank functions and investigate pipeline, cache and DMA costs. Selected workloads support experimental calibrated estimates. |

| [Memory](docs/user-guide/memory.md) | [Debug](docs/user-guide/debugging.md) |
|---|---|
| ![Firmware sections and symbol allocation in Memory](docs/images/memory.webp) | ![Virtual hardware and peripheral observations in Debug](docs/images/debug.webp) |
| Find large symbols and check which buffers landed in flash, internal RAM or SDRAM. | Inspect pin levels, registers and interrupt activity to track down stalled or silent firmware. |

## How it works

~~~text
ARM ELF → Renode (Cortex-M7) ↔ Virtual peripherals ↔ SeedBench
                  │               GPIO, ADC, SAI     Controls, LEDs, WAV
                  └─ Optional trace → SeedTiming → Performance report
~~~

A local Python worker supervises Renode. Its virtual codec feeds stereo samples through the emulated DMA and interrupt path. A separate run captures a bounded trace for offline analysis. [Follow a stereo frame](docs/development/architecture.md#follow-a-stereo-frame).

## How close are the cycle estimates?

On a physical **Daisy Seed3 at 400 MHz**, the M31.1 model estimated typical audio callback cost with **3.68% median absolute error** across 30 held-out workload families. The Performance workspace uses this model for supported internal-memory workloads.

| Callback timing metric | Result |
| --- | ---: |
| Median absolute percentage error across 15 original DSP workloads | 1.82% |
| Median across 15 isolated DaisyExamples callbacks | 6.98% |
| 95th percentile of absolute percentage error across all 30 families | 11.44% |
| Largest underestimate of a family's median cost | 16.16% |

Use these estimates to compare DSP workloads. A callback can still miss a deadline even when its typical cost looks low. [See the measurement method and limits](docs/development/timing-model.md#seed3-hardware-validation).

## Current limits

- **Hardware** · [Board profiles](docs/compatibility/boards.md) cover selected paths. Full bootloader execution, USB enumeration and device flashing are unsupported.
- **Audio** · Offline rendering accepts 48 kHz stereo PCM16 WAV files up to 120 seconds. [Live monitoring](docs/user-guide/audio.md) is opt-in and experimental. Dropouts can occur and physical round-trip latency is unverified.
- **Timing** · Missing device costs can affect the [experimental model](docs/development/timing-model.md). Calibration covers selected Seed3 workloads and excludes physical SDRAM timing. A low modeled demand cannot establish hardware headroom or a safe deadline.
- **Platform** · The native build targets Windows 11 x64. See [platform limits](docs/compatibility/limitations.md) and [startup troubleshooting](docs/getting-started/troubleshooting.md). Load only trusted files. Emulation runs with local user permissions.

## Contribute

Reproduce a firmware issue, add a [peripheral](docs/development/adding-peripherals.md) or [virtual component](docs/development/adding-components.md), improve the UI and guides, test Linux behavior or compare a model with a physical measurement. Start with [contributing](CONTRIBUTING.md) and the [test guide](docs/development/testing.md).

[Roadmap](ROADMAP.md) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md) · [Code of conduct](CODE_OF_CONDUCT.md)

## License and acknowledgments

SeedBench's original work is available under the [Apache License 2.0](LICENSE). See the [license scope](docs/licensing.md), [NOTICE](NOTICE) and [third-party notices](THIRD_PARTY_NOTICES.md) for retained terms and attribution.

Thanks to the Renode and libDaisy communities for the emulator and firmware library. SeedBench is an independent project. Electrosmith and Antmicro do not sponsor or endorse it, and the project has no affiliation with either company. Product names and trademarks belong to their respective owners.
