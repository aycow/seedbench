# Performance

![Performance workspace with a captured firmware run](../images/performance.webp)

For the Windows installer demos, select **Original trace capture**. Their virtual 64 MHz core clock is outside the calibrated 400 MHz Seed3 profile.

## Capture a run

Load a trusted ELF, set the board, inputs and controls, and stop buffered playback. Open **Performance**. Use the settings button beside **Analyze Performance** to select a preset. Close the inspector and click **Analyze Performance**. The worker starts a separate virtual board with the current settings. Prior knob movements, existing delay buffers and the live audio cursor do not carry across.

Choose **State-aware analysis** for experimental cycle estimates on supported Seed3 internal-memory workloads. Start with **Standard**. The [hardware scores](../development/timing-model.md#seed3-hardware-validation) describe typical callback cycles across workload families. Check the scope and evidence for your own capture.

| Preset | Callbacks | Detailed samples | Trace budget |
|---|---:|---:|---:|
| Quick | 256 | 6 | 32 MiB |
| Standard | 2,400 | 12 | 64 MiB |
| Detailed | 10,000 | 28 | 96 MiB |

**Custom** also lets you select the callback body or the broader software service interval. Service estimates include conversion and interrupt software. They exclude hardware entry latency and return.

### Original trace capture

Select **Original trace capture** for the earlier instruction trace workflow. It uses separate limits.

| Preset | Callback cap | Observation cap | Trace budget |
|---|---:|---:|---:|
| Quick | 5 | 6 ms | 8 MiB |
| Standard | 10 | 12 ms | 32 MiB |
| Detailed | 25 | 30 ms | 64 MiB |

These are virtual observation limits. Boot, decoding, analysis and saving take additional host time. Large blocks may produce fewer callbacks. Stripped or non-audio firmware can have no identified callback. **Custom** lets you bound time, translated instruction slots and storage. Use **Cancel** or Escape in Performance to stop a job. Switching workspaces alone can leave it running.

## If a trace fills up

For missing audio callbacks or a busy loop in **Original trace capture**, choose **Custom → Use 30,000 slots**. This caps the run at 1 ms and 30,000 translated instruction slots with an 8 MiB recording budget. Adjust the limits if needed. When storage runs out, **Retry shorter** starts a bounded attempt and **Edit limits** opens the controls. No automatic retry occurs. A retained earlier report still describes the previous successful capture. Check its firmware and capture metadata.

## Interpret a result

- **Overview** compares modeled callback demand with a nominal block budget. Select a completed callback to examine it. The adjacent evidence status identifies the experimental model. Choose **Evidence** to inspect assumptions and unknown service costs. Physical headroom is unavailable. An empty gauge can mean missing evidence. Even a value below 100% cannot guarantee that a real device will meet its deadline.
- **Execution** ranks functions and shows instruction details. Filter by name or address. Pipeline diagrams show bounded samples. A short sample cannot characterize every branch or cache state.
- **Memory & Bus** separates observed CPU data from modeled cache traffic and inferred DMA. Use **Audio Timing** to inspect intervals and partial blocks.
- **Optimizations** suggests experiments. Try a placement or model change against the same trace. Then rebuild the actual firmware, check its output and capture again. [Read the model limits](../development/timing-model.md).
- **Instruction profile → Capture instruction profile** is a separate cold boot using reset inputs. Use it for the instruction counts and flame graph and to populate Memory and Debug observations.

## Save and compare

**Export** writes JSON to a new path. Use **History → Open report** or **Compare report** to read it. Compare the firmware fingerprint, board, input, capture limits and model assumptions before interpreting differences. A warning about a different project means the displayed capture still represents its original state.

**History → Save analysis** stores an explicit local entry. Select **Keep replayable trace** if you need the underlying capture. Up to 12 entries can be saved. The source build keeps entries in `out/analysis-history` under the checkout. Windows installations use `%LOCALAPPDATA%\SeedBench\out\analysis-history`. With the app closed, back up the complete saved entry including `capture.dtrace` when present. **Replay trace** loads a trusted trace without another firmware run. A JSON export by itself lacks this replay data.

**Close run** releases temporary analysis data. Save first. Reports and traces can reveal paths, symbols, firmware bytes or input data. Review them before sharing.
