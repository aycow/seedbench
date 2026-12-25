# Test a change

Run from the root of a disposable development tree. Keep physical microphone and speaker access disabled. Run emulator scripts sequentially because some share `out/` filenames. Protect any existing results before rerunning a suite.

| Purpose | Command |
|---|---|
| Local guide links and virtual panel validation | `python scripts/check_docs.py` |
| Validate JSON Schema after Windows bootstrap | `python scripts/check_docs.py --schema` |
| Source checks without compilation or firmware runs | `python scripts/test.py --quick` |
| Windows source checks and Rust tests after [bootstrap](building.md) | `python scripts/test.py --without-examples` |
| Full suite including the two prepared native tests after building all examples | `python scripts/test.py --integration` |
| Hardware layers, geometry and negative tests with Pillow | `python hardware-assets/scripts/validate_assets.py` |
| Analyzer unit checks using [local Cargo settings](building.md#work-on-the-timing-model) | `cargo test --offline --locked --manifest-path timing/Cargo.toml` |
| Native unit checks using the same Cargo settings | `cargo test --offline --locked --manifest-path desktop-native/Cargo.toml` |
| Timer, ADC and GPIO with audio idle after the example build | `python examples/diagnostic/run.py` |

Use `python scripts/check_docs.py --archive path/to/source.zip` to validate every exported Markdown page against exact member names and heading links. This offline check covers ordinary inline links, images and reference definitions. Review external links separately.

For changes to audio, board bring-up or DMA, run the deeper sequence after preparing all examples. Review the **first** mismatch before updating any reference.

```powershell
python scripts/validate.py
python scripts/check_profiles.py
python scripts/audit_execution.py
python scripts/audit_matrix.py
python scripts/check_hardware.py
python scripts/check_stream.py
python scripts/check_controller.py
```

Check the exact loadable image and both channels. A unity result alone cannot rule out an accidental loopback. The half-gain case must produce a different output. Confirm the measured 96-frame reference delay and the additional 256 frames for SDRAM delay. The stereo matrix expects two blocks per configuration. Keep unsupported programs and build failures visible.

## Manual checks

1. Start the desktop with `python scripts/desktop.py run`. Verify that the base build opens without an example image. In a separate build with examples, verify that Gain & Bypass opens.
2. Follow the [first project](../getting-started/first-project.md) from a fresh profile. Switch boards, save, close, reopen, move the entire project, then repeat in a profile containing Unicode characters.
3. Verify Quick, Standard and Detailed captures, cancellation, recovery, report export and history. Try an invalid file and ensure the previous valid work remains available.
4. Inspect residual processes and temporary sessions after closing, both with firmware stopped and during an active run. Check that saved files remain intact.
5. For performance measurements record machine load, OS caches and profile state. Distinguish working set, private bytes and unique resident memory. Compare multiple launches on one machine. Do not compare VM timings directly with physical performance.

## Automation

The public Actions definitions cover linting, formatting, source tests, schema and asset checks, and a Windows source build. They never acquire the gated firmware SDK or upload build artifacts. Use the integration command on an authorized build machine to exercise the two normally ignored native tests, firmware boot, stereo and register checks. Keep [private package checks](building.md#private-windows-packaging) separate. They require additional inputs and a Windows client without development tools for installation tests.
