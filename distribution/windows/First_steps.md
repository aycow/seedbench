# Your first signal

Try the wired **Gain & Bypass** project on Seed3. Leave the generated input selected. The ARM firmware reads two analog inputs, calculates gain and drives an indicator. Run starts silently. Open Audio setup for optional device monitoring. Live input is experimental. Start muted with headphones turned down and speakers disconnected. Emergency mute can cut abruptly. No physical round-trip latency is guaranteed.

The five examples are included. Review licenses/upstream.txt before using the ARM emulator.

## Watch the firmware respond

1. Launch SeedBench. Gain & Bypass opens stopped. To reset it, select **controls** under **Examples** in the project menu. If the example is missing, close the app, run setup again and relaunch.
2. Leave Expression at 100%, Bypass off and Mute released. Wait for **Ready**, then choose **Run** or press **F5**. Give the emulated board time to boot.
3. In **Interact** mode, drag Gain to zero or press **F7**. Watch **Signal** on D5 go dark. Raise Gain or press **F8** for full position. The LED should light again.

The firmware multiplies Gain by Expression and an encoder factor that starts at one half. D5 indicates a positive gain. It can stay lit even when the input is silent. A zero factor can leave Signal off even when Gain is high. If you pressed the encoder to reset it, turn it up a few steps. With Gain at zero, toggle Bypass with **F9**. Signal should light while Bypass is on and go dark when you switch it off. Hold Mute to override bypass. Allow for debounce and emulation delay.

## Keyboard shortcuts in the Windows application

With the firmware stopped, **Ctrl+P** loads the included stereo passthrough example and replaces the current workspace. Save your project first. **F11** renders the selected audio. **Ctrl+J** exports the result to a new WAV. Use **Ctrl+S** to save a new project and **Ctrl+O** to reopen one. Choose **Ctrl+K** for Quick analysis and **Ctrl+E** to export the current report to JSON. Timing estimates are experimental on the supported profile. These shortcuts work outside text fields and dialogs, after the current operation completes.

## Next steps

- **Process audio.** Stop with **F6**. In Audio, keep the sample input or import a short 48 kHz stereo PCM16 WAV. Choose **Render** and inspect the processed waveform. **Export** to a new file.
- **Change the circuit.** Stop first, then wire controls. Choose **Save project** in the project menu and use a new folder. Record control events separately.
- **Inspect execution.** Open Memory for the image layout and Debug for execution observations. In Performance, choose **Quick** in settings and **Analyze Performance**. This starts a separate virtual board. Results are experimental.
- **Try another program.** Browse other examples or load your firmware. If something fails, check troubleshooting.


## Setup recovery

Close SeedBench. Preserve projects and any .previous or .incoming folder. If interrupted, copy the whole installation to a separate safe location before attempting recovery. Do not merge a partial tree. Recover the last complete copy or reinstall into a clean location after uninstalling. Ask for assistance if files from different versions are mixed.
