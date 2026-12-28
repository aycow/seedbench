# Original SeedBench demonstrations

These five programs target the Seed3 and Seed2 DFM **virtual profiles only**. They assume the virtual codec, ADC triggers, clock behavior and mapped memory. Do not flash a physical board. No SDK, vendor header, RTOS, HAL, libDaisy, DaisySP or runtime library is part of these builds. The startup, vectors, linker layout, register access, interrupt handling and sample processing are first-party Apache-2.0 source. See the [project license](../../LICENSE).

## Rebuild and test

From the source root in a prepared developer checkout, use the project's Arm GNU Embedded Toolchain 10-2020-q4-major (10.2.1 20201103) and Python. The compiler and binutils are build tools. Renode and the normal Python test environment are needed for verification.

```powershell
python examples/minimal/build.py
python examples/minimal/verify.py
```

Pass `--tools <bin-directory>` to the build or `--renode <executable>` to verification for a different location. Both commands accept `--out <folder>`. Run twice into different directories and compare the SHA-256 digests printed for each ELF. The default directory is `out/windows/demos`. For each example it contains a linker map, flash image, symbol table, ELF section details and a `runtime` pair of ELF and JSON manifest. A full check writes `verification.json` after every case passes. Use `--board seed3 --example filter` for a focused test. An existing source installation can open any of these ELFs directly.

The build copies only the three firmware inputs into its working directory and links only `start.o` and `demo.o`. It refuses unexpected input objects, unresolved symbols, mismatched entry points, wrong stack location and flash overflow. The linker rejects initialized data and global constructors. The reset handler enables floating point and clears BSS. DMA1 stream 1 half/full interrupts feed the stereo `Process` callback in 48-frame blocks. The virtual ADC supplies A0 and A1 through stream 2. All audio and GPIO behavior comes from ARM execution.

## Try the examples

| ELF | Controls and expected result |
|---|---|
| controls | A0 Gain and A1 Expression multiply with encoder trim, initially 50%. D0 bypass gives unity and lights the onboard LED. D1 mute takes precedence. D2/D3 turn the encoder and D4 resets trim to zero. D5 indicates nonzero gain, even with silent input. D6 is a pulse output. |
| filter | A0 adjusts the cutoff of a stereo single-pole low-pass. A1 sets the output level. Compare the spectrum at low and high cutoff, then inspect Process in Performance. |
| echo | A0 sets delay from 2,400 through 14,399 frames. A1 sets feedback from zero to just below 85%. The stereo ring occupies 128 KiB of SDRAM starting at 0xC0000000. Look for the .delay section in Memory. |
| passthrough | Compare both channels with the input after the 96-frame DMA latency. |
| diagnostic | Move A0 and A1 across halfway to change the onboard LED and D5. No SAI stream is started. Use the hardware view. |

Verification uses [the standard controls](../../hardware/example.json), digital sample vectors, virtual GPIO, the profiler and both board models. It opens no physical audio devices. The diagnostic intentionally provides no audio callback. It also serves as an example of firmware that cannot yield audio timing measurements.

