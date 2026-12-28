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

## Seed3 hardware validation

The M31.1 study compared forecasts with cycle counts on a physical Daisy Seed3 at 400 MHz. The model and predictions were frozen before the held-out hardware results were opened. These are project measurements of the calibrated estimator. The emulator itself still runs on Renode virtual time.

Each of 30 application families ran for 512 blocks. The estimator sampled 12 detailed traces per family. The study compared the predicted and measured **median callback cycles** in each family. It calculated `100 × abs(predicted − measured) / measured` and weighted families equally. Using the first value that reaches each percentile gives the 15th and 29th sorted errors for the median and P95.

| Measurement | M31.1 result |
| --- | ---: |
| Median absolute percentage error | 3.68% |
| P95 absolute percentage error | 11.44% |
| Largest underestimate of median cycles | 16.16% |
| Spearman rank correlation | 0.9982 |
| Matching digital output fingerprints in the 30 application runs | 15,360 / 15,360 |

The 15 original DSP families compiled with `-O2` had a median error of 1.82%. The 15 isolated callbacks from one DaisyExamples revision compiled with `-Os` had a median error of 6.98%. Seven included a layout conversion. The groups differ in both code and compiler settings. The study did not test 15 complete third-party products.

The 95% bootstrap interval for the overall median was 1.70–5.78% across 10,000 whole-family resamples. An individual callback can have a larger error. The percentiles describe differences between families, not the slowest blocks within a run. Output fingerprints check digital behavior separately from timing.

The calibrated path requires a verified Seed3 clock configuration, fixed stereo DMA framing and a supported 48 or 96 kHz rate. Check the profile shown in the report. These results do not establish whole-system cycle accuracy, deadline safety, Seed2 DFM timing, external SDRAM costs or live audio latency.

## Source orientation

`timing/session.py` supervises acquisition and replay. `timing/src/` contains the standalone analyzer. Original trace capture uses `timing/profiles/h750.json`. [State-aware analysis](../../timing/calibrated30.py) selects the [M31.1 scheduler](../../study31/model/src/main.rs) for eligible paths. The native integration is in `desktop-native/src/perf/`. Compare model changes with hand-computable instruction sequences and old traces, then test fresh execution independently. Never fit the model to a desired utilization figure.
