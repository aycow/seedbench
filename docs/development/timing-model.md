# Interpret an offline timing experiment

SeedTiming estimates costs for a bounded trace of an emulated path. The [Performance workspace](../user-guide/performance.md) starts a separate worker only when requested. Firmware initialization can dominate wall time, especially for tiny windows. Host duration cannot be converted into board CPU load.

## Reproduce a comparison

1. Record the firmware digest, board, input identity, panel state, model profile and capture bounds. Stop live playback. Choose a short window with a known callback symbol.
2. Inspect the completed callback count, missing evidence, unsupported operations and partial intervals. Check output correctness independently. No completed callback means there may be no usable demand estimate.
3. Save the analysis with its trace. Change one cache, memory placement or bus assumption under **Model** and compare on the retained trace. This holds the execution path fixed.
4. For a real optimization, rebuild externally, load that image, verify PCM and capture again. A placement suggestion does not demonstrate a successful link, valid DMA access or changed execution path.

## Interpret the numbers

The nominal callback budget equals core frequency multiplied by frames per block and divided by sample rate. For 400 MHz, 48 frames and 48 kHz, that is 400,000 nominal cycles. The demand gauge compares a modeled cost with that budget. Instructions, translated slots and virtual nanoseconds are distinct units. Failed conditions, incomplete memory observations, inferred DMA, arbitration and initial cache state can all affect the result.

Check the evidence label beside the gauge. When the model cannot assign a cost to an observed request, the conditional estimate leaves it unpriced. Subtracting that percentage from 100 would suggest hardware headroom the trace cannot establish. A missing estimate means insufficient evidence, even for an apparently simple callback.

Selected Seed3 callback paths use a model calibrated against physical measurements. The estimates describe modeled execution costs. They cannot certify whole-system deadlines, external SDRAM timing or live input latency.

The pipeline viewer uses bounded samples. The trace may contain only a prefix of the emulated interval. Function rankings and cache views are bounded too. Sensitivity is a comparison between assumptions. It supplies no physical calibration or statistical confidence interval. Validate deadline and thermal conclusions on real hardware.

## Source orientation

`timing/session.py` supervises acquisition and replay. `timing/src/` contains the standalone analyzer. The default model is in `timing/profiles/h750.json`. The native integration is in `desktop-native/src/perf/`. Compare model changes with hand-computable instruction sequences and old traces, then test fresh execution independently. Never fit the model to a desired utilization figure.
