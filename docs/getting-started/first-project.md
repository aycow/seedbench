# Your first signal

Try the wired **Gain & Bypass** project on Seed3. Leave the generated input selected. The ARM firmware reads two analog inputs, calculates gain and drives an indicator. The desktop stays muted.

For the optional introduction, run `python scripts/desktop.py run --welcome` after building the examples. Choose **Explore Gain & Bypass**. A normal `python scripts/desktop.py run` skips this extra screen.

## Watch the firmware respond

1. Launch a [source build with examples](../development/building.md#build-the-examples). Gain & Bypass opens stopped. To reset it, select **controls** under **Examples** in the project menu. If the example is missing, close the app, complete the example build and relaunch.
2. Leave Expression at 100%, Bypass off and Mute released. Wait for **Ready**, then choose **Run** or press **F5**. Give the emulated board time to boot.
3. In **Interact** mode, drag Gain to zero or press **F7**. Watch **Signal** on D5 go dark. Raise Gain or press **F8** for full position. The LED should light again.

The [firmware](../../benchmarks/controls.cpp) multiplies Gain by Expression and an encoder factor that starts at one half. D5 indicates a positive gain. It can stay lit even when the input is silent. A zero factor can leave Signal off even when Gain is high. If you pressed the encoder to reset it, turn it up a few steps. Toggle Bypass and look for the onboard LED. Hold Mute to override bypass. Allow for debounce and emulation delay.

## Next steps

- **Process audio.** Stop with **F6**. In [Audio](../user-guide/audio.md), keep the sample input or import a short 48 kHz stereo PCM16 WAV. Choose **Render** and inspect the processed waveform. **Export** to a new file.
- **Change the circuit.** Stop first, then [wire controls](../user-guide/virtual-hardware.md). Choose **Save project** in the project menu and use a new folder. [Record control events](../user-guide/project-files.md) separately.
- **Inspect execution.** Open [Memory](../user-guide/memory.md) for the image layout and [Debug](../user-guide/debugging.md) for execution observations. In [Performance](../user-guide/performance.md), choose **Quick** in settings and **Analyze Performance**. This starts a separate virtual board. Results are experimental.
- **Try another program.** Browse [other examples](../../examples/README.md) or [load your firmware](loading-firmware.md). If something fails, check [troubleshooting](troubleshooting.md).
