# Render a stereo file

![Audio view with stereo input, processed output and analysis tools](../images/audio.webp)

Stop execution. Select **Audio** and choose **Import** for a stereo **48 kHz, 16-bit PCM WAV** up to 120 seconds. For a quick check leave the built-in input selected. Set controls in the rack or Workbench and click **Render**. Wait for the processed track, then **Export** to a fresh WAV name.

The program boots the ELF again for an offline render. Samples enter through the virtual codec and come back through the firmware's transmit path. Even passthrough has latency. The supplied 48-frame passthrough uses two DMA halves, so compare input frame 0 with output frame 96. Other block sizes and effects can produce different delays and tails.

## Read the view

- Compare **Input** with **Processed**. Use **Overlay** for alignment and **Fit** to reset the time axis. **+6 dB**, when visible, changes display gain only.
- Use **Analysis** to inspect the scope, spectrum and levels. A short window shows only part of a changing signal. Compare the same interval on each track.
- **Rack** shows compatible project controls and buffer settings. Re-render after changing a control. Offline rendering works without opening a device.

## Live instrument monitoring

Open **Audio setup → Live instrument → Find devices**. Select the input and output on your interface and the channel your instrument uses. Start with low headphone volume and open muted. Check the input meter before gradually raising the monitor level. Press **F6** to stop.

Live monitoring is experimental. Changes to the monitor level and dry mix fade over 10 ms. Dropouts can still occur. Software queue times exclude parts of the physical signal path. Use offline rendering for reproducible audio comparisons.

## Buffered operation

Interactive **Run** can fall behind on demanding firmware. A larger host buffer may reduce gaps at the cost of latency. Host buffer frames and prebuffer blocks do not change the block size compiled into the ARM program. **Check I/O** includes startup losses. Inspect Diagnostics and record counter values before stopping. Use offline rendering for comparisons.

For changing controls over time, [record a take](project-files.md). For firmware that never starts SAI, use [Debug](debugging.md) instead.
