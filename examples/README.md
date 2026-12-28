# Example projects

Start with [Gain & Bypass](../docs/getting-started/first-project.md) to see an ARM program read a virtual knob and drive an LED. Use the other examples to compare stereo alignment, effects and processor demand on the same input.

For timing experiments, start with the [Performance guide](../docs/user-guide/performance.md). The [hardware benchmarks](../docs/development/timing-model.md#seed3-hardware-validation) cover selected callback workloads. Results for external SDRAM and Seed2 DFM remain unverified.

## Build and open

1. Follow the [Windows setup and manual SDK preparation](../docs/development/building.md#build-the-examples). From the root, run `python scripts/bootstrap.py --examples` to compile all eight audio targets. Then run `python scripts/desktop.py build` and `python scripts/desktop.py run`.
2. Open the project menu and select a target under **Examples**, or choose **Open project** and enter the absolute local path to the corresponding `.daisy` file below. Each template starts on **Seed3** with a generated stereo input. You can stop execution, switch to **Seed2 DFM** and repeat the comparison.
3. Choose **Audio → Render**. The input and processed lanes show separate signals. Use a short, trusted 48 kHz stereo PCM16 file for another test. [Read the waveforms and spectrum](../docs/user-guide/audio.md).
4. After editing firmware, use `python scripts/build.py controls`, substituting the target name from the table. Reopen the example to load the changed image. For **half**, follow the separate instructions below.

## What to expect

| Target and project | Firmware source | Controls and expected result |
|---|---|---|
| [controls](controls.daisy) | [Gain & Bypass](../benchmarks/controls.cpp) | Gain (A0), Expression (A1) and the encoder (D2–D4) set the multiplier. Signal on D5 means gain is positive, even for silence. Bypass (D0) lights the onboard LED. Mute (D1) overrides it in the audio path. |
| [passthrough](passthrough.daisy) | [Stereo passthrough](../firmware/main.cpp) | No panel controls. Both channels retain their samples after 96 frames of initial silence in the reference configuration. Compare aligned signals. |
| `half` | [Half gain](../firmware/main.cpp) · [build flag](../firmware/Makefile) | No panel controls. The same stereo program compiled with `HALF_GAIN` scales both channels by 0.5. Small integer sample differences can arise from quantization. |
| [biquad](biquad.daisy) | [Second-order filter](../benchmarks/biquad.cpp) | No panel controls. Compare high frequencies in the input and output spectra. The coefficients are compiled in. |
| [delay](delay.daisy) | [SDRAM delay](../benchmarks/delay.cpp) | No panel controls. Expect 256 extra frames of delay on each channel, 352 total. Look for the 2,048-byte `history` buffer in SDRAM. No feedback path. |
| [ambience](ambience.daisy) | [Room ambience](../benchmarks/ambience.cpp) | Raise Mix (A0) and vary Decay (A1). Compare the dry input with the wet output. Rendering captures one second of tail, which can truncate a long decay. |
| [reverb](reverb.daisy) | [Fixed reverb](../benchmarks/reverb.cpp) | No panel controls. Two feedback combs and a diffuser per channel create a decaying tail. Compare the result with passthrough. Mix and decay are fixed. |
| [dsp](dsp.daisy) | [All-pass cascade](../benchmarks/dsp.cpp) | No panel controls. Inspect the 24-stage filter loop in Performance. The waveform changes even when magnitudes are similar. Buffered processing can fall behind. |

**Half gain** shares the passthrough layout. Open **passthrough**, then **Load ELF** and enter the full path to `firmware/build-half/half.elf`. Use the same input and compare the aligned output amplitudes. There is no separate menu item for this variant.

**Hardware diagnostics** can run without starting audio. The [timer and control example](diagnostic/README.md) builds separately and uses a headless panel to check ADC, GPIO, the encoder and TIM5 on both profiles. In the interactive **controls** demo, the audio callback polls the controls. D6 toggles every two callbacks and can change faster than the display samples it.

## Compare builds

The default passthrough image lives under `firmware/build`. Other audio builds live under `firmware/build-half` or `benchmarks/build-<target>`. Each build writes a JSON record with the image identity and toolchain details. Keep board, input and initial control state fixed when comparing results. [Performance estimates](../docs/development/timing-model.md) remain experimental.

Each editable template starts with an empty hash so SeedBench can bind it to the local example. **Save project** writes a fingerprint. Save to a fresh folder outside the repository to preserve the template.

Original source, build recipes and project configurations use [Apache-2.0](../LICENSE). The [SDK and other dependencies](../docs/licensing.md#local-builds) retain separate terms. No precompiled firmware is included.
