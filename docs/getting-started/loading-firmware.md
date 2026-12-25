# Load your own firmware

Compile with your normal Daisy Seed toolchain. Keep the unmodified 32-bit little-endian ARM executable in ELF format, preferably with its symbol table. A flat binary or a DFU file does not carry the necessary layout information. No SeedBench library needs to be linked. Open only trusted local files.

1. Stop execution. Save your existing work, then choose **New workbench** from the project menu for a blank panel. Alternatively, keep a panel that already matches your firmware.
2. Choose the matching [board profile](../compatibility/boards.md). Select **Load ELF** and open the compiled `.elf` file, up to 32 MiB. In the source build, paste the absolute local path without quotes and click **Continue**. Check the filename and hover over it to inspect its fingerprint.
3. Open **Memory** and check that the expected banks and symbols appear. For a stripped build expect less detail and possibly no callback names.
4. Add and wire the required [virtual hardware](../user-guide/virtual-hardware.md). Match the pin assignments, active levels and encoder order in the firmware. A pot on A0 does nothing for code sampling A1.
5. Use **Run** for supported interactive sessions or **Audio → Render** for deterministic file processing. For firmware without an audio callback, use a short **Performance** capture or instruction profile and inspect GPIO and IRQ observations. An empty audio track is expected.
6. Save the project in its own folder. After recompiling, reload the new ELF explicitly and save a new project version to avoid a fingerprint collision.

See [layouts](../compatibility/firmware.md) for flash, SRAM and QSPI limits. If execution stops in startup code, check for unsupported USB or external devices before changing DSP code.
