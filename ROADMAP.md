# SeedBench roadmap

Current priorities depend on reproducible reports, available hardware comparisons and contributor interest. See [what works today](docs/compatibility/limitations.md).

## Firmware and virtual hardware

- Reproduce more firmware from source and publish the expected behavior for each case.
- Extend timer, serial, DMA and peripheral coverage where specific programs diverge.
- Expose the first unsupported register access or startup wait in diagnostics.

## Audio and performance

- Measure buffered streaming gaps across hosts and improve startup stability while preserving repeatable offline rendering.
- Develop comparison tools for matched firmware, input and physical measurements.
- Calibrate timing assumptions against those measurements, with explicit uncertainty for unsupported paths.

## Desktop and platforms

- Improve keyboard navigation, chart accessibility, focus visibility and small-screen layouts.
- Test Linux headless emulation and desktop operation independently.
- Investigate the toolchain and graphics requirements for macOS.

## Community examples

Add small projects that connect an individual virtual control to an observable change in firmware output. Pair each example with a build recipe, pin map and short comparison exercise.

[Contribute a test, example or measurement](CONTRIBUTING.md).
