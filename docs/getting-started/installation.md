# Start SeedBench on Windows

To run the bundled demos, use the [Windows installer guide](windows.md). To compile the program yourself, follow the [Windows build guide](../development/building.md).

## Build from source

| Goal | What to prepare |
|---|---|
| Open your own ARM ELF | [Build the application](../development/building.md#build-the-application) with the default bootstrap. Then [load your firmware](loading-firmware.md). |
| Run Gain & Bypass | [Prepare the example SDK](../development/building.md#build-the-examples) before using `--examples`. Follow [your first signal](first-project.md). |
| Test a change | Choose the [test command](../development/testing.md) that matches your available dependencies. |
| Regenerate the artwork | Follow the [optional Blender workflow](../../hardware-assets/README.md). The native build already includes the finished artwork. |

## Launch again

Use `python scripts/desktop.py run` from the prepared checkout. Keep the checkout, the hidden `.deps` directory and the files under `out/seedbench` together. The native executable relies on the local emulator, worker and supporting files. Rebuild with `python scripts/desktop.py build` after changing Rust code or embedded assets.

If a source file dialog asks for a path, paste the complete local path without quotation marks and choose **Continue**. Save projects, WAV exports and recordings outside the checkout. Keep backups of any [saved analyses](../user-guide/performance.md#save-and-compare) before changing a development tree.

## Open an earlier project

Keep the original project folder intact. Start the new build and follow [Open an older project](../user-guide/project-files.md#open-an-older-project). For startup or display problems, see [troubleshooting](troubleshooting.md).

## Settings

Packaged builds keep per-user state under `%LOCALAPPDATA%\SeedBench`. When SeedBench preferences are absent, the application can read compatible settings from the previous application folder. It leaves the original files in place. Source builds do not rely on those packaged preferences.
