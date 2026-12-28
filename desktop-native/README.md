# Native Rust desktop

This is the primary SeedBench desktop. It draws the Workbench, Audio, Performance, Memory and Debug workspaces using egui and wgpu. A local Python worker supervises Renode. The optional Tauri client in `desktop/` is retained for development and comparison. It has separate features and test coverage. The native build requires neither Tauri nor a web development environment.

## Build and run

Use the Windows x64 [source build guide](../docs/development/building.md). For the wired demonstration, complete the [example SDK prerequisite](../docs/development/building.md#build-the-examples) first. Otherwise omit `--examples` and bring a trusted ELF.

~~~powershell
python scripts/bootstrap.py --examples
python scripts/desktop.py build
python scripts/desktop.py run
~~~

Run commands from the repository root. The launcher selects the local Python environment, the native executable at `out/seedbench/SeedBench.exe` and the analyzers at `out/seedbench/SeedTiming.exe` and `out/seedbench/SeedTiming-M30.exe`. Keep the source checkout and dependencies in place. A bare executable lacks the backend and firmware.

## Try it

Start with [Gain & Bypass](../docs/getting-started/first-project.md). In [Interact mode](../docs/user-guide/workbench.md), change Gain or toggle Bypass. Use [Audio](../docs/user-guide/audio.md) to render files. Physical audio is opt-in. Open **Audio setup** to try experimental monitoring. For a separate experimental capture, see [Performance](../docs/user-guide/performance.md) and [timing assumptions](../docs/development/timing-model.md).

The [Seed3 timing results](../docs/development/timing-model.md#seed3-hardware-validation) apply to the M31.1 model in **State-aware analysis**. The calibrated executable retains the earlier M30 filename.

## Development

- [Architecture](../docs/development/architecture.md) describes the worker, firmware and analysis boundary.
- [Hardware assets](../hardware-assets/README.md) explains the 18 embedded WebP layers and regeneration. Blender is optional.
- [Virtual controls](../docs/user-guide/virtual-hardware.md) and [adding components](../docs/development/adding-components.md) cover pin assignment and testing.
- [Testing](../docs/development/testing.md) covers Rust and Python checks. Use `python scripts/test.py --integration` with prepared examples to include the normally ignored pointer and worker tests.
- [Known limitations](../docs/compatibility/limitations.md) distinguish virtual observations from hardware measurements.
