# From ELF to virtual hardware

A normal Daisy firmware build produces the program. No custom callback shim or SeedBench-specific library is linked. Renode runs the compiled ARM instructions. The native Rust desktop owns the UI and asks a local Python worker to prepare files and supervise sessions.

```mermaid
flowchart LR
  Source["C++ and libDaisy"] --> Compiler["Arm toolchain"] --> ELF["ARM ELF"]
  ELF --> Check["Validate headers and fingerprint"]
  Check --> Map["Map segments and vectors"]
  Map --> Reset["Reset or application handoff"]
  Reset --> CPU["Cortex-M7 in Renode"]
  CPU <--> RAM["Internal RAM and SDRAM"]
  CPU --> Devices["GPIO, ADC and audio registers"]
  Devices --> IRQ["NVIC and interrupts"]
  IRQ --> CPU
  Panel["Virtual controls"] --> Devices
  Devices --> LEDs["LED and pin observations"]
```

Board straps and wiring belong in `platforms/`. Shared register models live in `peripherals/`. The loader uses internal flash or one of the [modeled handoffs](../compatibility/firmware.md). Initialization, waits and interrupt handlers run as compiled. The Workbench maps a part to a simulated signal through `hardware/`. A virtual knob changes an ADC input. Only firmware decides how that affects a buffer.

## Follow a stereo frame

```mermaid
flowchart TD
  WAV["Input WAV or deterministic fixture"] --> ADC["Digital codec input"]
  ADC --> RX["SAI1 B receive FIFO"]
  RX --> DMAin["DMAMUX request 88 and DMA1 stream 1"]
  DMAin --> Buf["Receive half buffer"]
  Buf --> ISR["Half or full DMA interrupt"]
  ISR --> Callback["ARM firmware audio callback"]
  Callback --> TXBuf["Transmit buffer"]
  TXBuf --> DMAout["DMAMUX request 87 and DMA1 stream 0"]
  DMAout --> TX["SAI1 A transmit FIFO"]
  TX --> DAC["Digital codec capture"]
  DAC --> Export["Host waveform and WAV export"]
```

This diagram follows the supplied reference path. DMA works on buffers, so even unity passthrough has latency. The captured waveform comes from the transmit path. `audio/` contains the codec model and WAV helpers. `live/` owns the optional buffered transport. Host wall time, virtual time and DSP callback counts answer different questions.

## Isolate observation from normal execution

```mermaid
flowchart LR
  UI["Native Performance workspace"] --> Request["ELF, panel, input and limits"]
  Request --> Capture["Separate Renode execution"]
  Capture --> Trace["Bounded trace"]
  Trace --> Analyze["SeedTiming offline analysis"]
  Analyze --> Report["Report and assumptions"]
  Report --> UI
  Trace --> Compare["Replay under another model"]
  Compare --> Analyze
```

Analysis is opt-in. The worker uses a separate boot and a bounded observation interval. Replay changes model assumptions on the recorded path. A changed build or altered control sequence needs fresh execution. The separate instruction profile provides approximate stacks and device snapshots.

The source build uses a prepared checkout. The private packaging recipe assembles application-local runtimes in a separate staging area. The optional Tauri frontend stays separate. Keep file handling out of the board model and do not derive board timing from host frame rate.

[Build](building.md) · [Verify](testing.md) · [Timing assumptions](timing-model.md)
