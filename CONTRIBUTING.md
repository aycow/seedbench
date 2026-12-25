# Contribute to SeedBench

A useful first contribution can be as small as the first register read that differs from hardware, the missing step in a build guide or a minimal firmware example with a known output. Check the [known limits](docs/compatibility/limitations.md) and existing issues before opening a new report.

## Start a development checkout

1. Follow the [Windows build guide](docs/development/building.md). Use `python scripts/bootstrap.py` for the desktop and analyzer. Use `python scripts/bootstrap.py --examples` only after completing the separate SDK preparation.
2. Build with `python scripts/desktop.py build` and launch with `python scripts/desktop.py run`. Rebuild after native code or embedded artwork changes.
3. Read the [architecture guide](docs/development/architecture.md). The Rust desktop in `desktop-native/` sends requests to `scripts/desktop_host.py`. Renode runs the ELF. Board wiring lives in `platforms/`, register models in `peripherals/`, virtual controls in `hardware/` and file handling in `audio/`. The optional analyzer lives in `timing/`.
4. Create a focused branch. Reproduce the issue with a bounded test. Use synthetic inputs, explicit expected values and a timeout. Keep the program under test unchanged when correcting an emulator defect.

## Choose an area

- **Firmware compatibility** · Report the source revision where public, toolchain, ELF digest, memory layout, board and first unexpected observation. Distinguish a compiler error from a boot failure or a wrong output. Check both board profiles where applicable.
- **Example firmware** · Start with an [original demo](examples/README.md). Supply source, reproducible build settings, board, pin mapping, synthetic input and expected behavior. Keep binaries local. A new desktop target also needs a build target, a worker example ID, a menu entry, a panel, a test and documentation. Check `scripts/build.py`, `scripts/package.py`, `scripts/desktop_host.py` and `scripts/check_docs.py` for target lists.
- **Virtual hardware** · Follow the [component guide](docs/development/adding-components.md). Check pin conflicts, keyboard access, interaction, save/reopen and replay.
- **Peripheral emulation** · Follow the [register model guide](docs/development/adding-peripherals.md). Include the first divergent access, a minimal redacted trace and the public reference for the expected behavior.
- **Performance** · Separate host wall time, virtual execution and [modeled demand](docs/development/timing-model.md). Record callback counts, missing evidence, model and cache settings, warm-up, host load and the memory metric. Include failed runs and outliers.
- **Hardware comparisons** · Share measurements already obtained under safe conditions. Include the board revision, clock, buffer size, firmware identity, input, method, units, sample count and uncertainty. Match the virtual run to those conditions and describe differences.
- **UI, accessibility and docs** · Reproduce the issue with a stock demo. Include the display resolution and scale or the exact guide section. Keep expensive work off the UI thread. Check narrow windows and enlarged text.
- **Platform support** · Report the operating system, architecture, graphics backend and first failing command. Keep headless checks and graphical desktop results separate.

## Test and open a pull request

Run `python scripts/check_docs.py` and `python scripts/test.py --quick` for source changes. After bootstrap, run `python scripts/test.py --without-examples`. With all eight examples built, use `python scripts/test.py --integration`. See the [test guide](docs/development/testing.md) for emulator, timing and artwork checks.

Format Rust changes with `cargo fmt --manifest-path desktop-native/Cargo.toml` or `cargo fmt --manifest-path timing/Cargo.toml` as applicable. Check the diff and avoid unrelated reformatting. Keep error messages useful, bound file reads and pass subprocess arguments separately.

In the pull request, explain what changed for the user, the smallest reproduction, affected profiles, test commands, results and remaining gaps. Link the issue if applicable. Update the relevant guide. Supply safe before-and-after screenshots for visual changes. Identify any new dependency, its origin, version, license and notice requirements.

Keep private firmware, recordings, traces, personal paths, device identifiers and credentials out of issues and commits. Use the [private security process](SECURITY.md) for sensitive findings. Follow the [code of conduct](CODE_OF_CONDUCT.md).

## Contribution terms

Submit only work you have the right to contribute. Under [section 5 of Apache-2.0](LICENSE), contributions intentionally submitted for inclusion in SeedBench use those terms by default, subject to the exceptions in that section. Flag any different terms explicitly before submission. Retain upstream notices and identify adapted code. See the [licensing guide](docs/licensing.md). No separate contributor agreement or DCO sign-off is required.
