# Check the board without starting audio

This source-only example exercises the simulated timer, encoder, digital I/O and ADC scan while the audio stream stays idle. It runs in Renode on Seed3 and Seed2 DFM. The harness uses the headless [panel](panel.json). Audio-oriented desktop commands can wait for a stream that never starts.

## Run it

Use the [Windows development setup](../../docs/development/building.md) and complete the manual SDK preparation and `python scripts/bootstrap.py --examples`. From the repository root run

```powershell
python examples/diagnostic/run.py
```

The script copies [main.cpp](main.cpp) and the [Makefile](Makefile) to `out/seedbench/diagnostic` before building against the local libDaisy archive. It checks the internal-flash ELF and checks for linked USB driver symbols. It then starts a fresh emulation per board. No external device, sound input, board programming or USB connection is needed. Keep the generated binaries and session directories local.

## What to expect

A TIM5 interrupt increments a counter. On a new tick the main loop polls the controls. Check the two lines of results for five true checks per board. Inspect `out/seedbench/diagnostic/results.json` for the ELF hash, source hashes, counters, virtual timestamps and each expected and observed output.

| Input or state | Expected observation |
|---|---|
| A0 starts at 0.25, A1 at 1 | D5 stays low because their product is below 0.5. |
| Raise A0 to 0.55 | D5 goes high. |
| Turn the encoder on D2 and D3 one step up | Threshold increases to 0.6. D5 goes low. Turn back one step and D5 goes high. |
| Turn up twice and press D4 | D5 goes low and then high as the press restores 0.5. |
| Reduce A1 to 0.2 | D5 goes low again. |
| Toggle Force on D0 | Both D5 and the on-board LED light up. |
| Hold Inhibit on D1 | D5 turns off while the on-board LED stays on. Releasing D1 restores D5. |
| Toggle Force off | Both indicators turn off. |

D6 changes state every 64 timer ticks. The harness checks that it sees both states, that ADC transfers advance without reported errors and that audio slots and both audio DMA word counts remain zero. The sample times include settling time for debounce. This is a functional check. It cannot establish hardware interrupt latency or pin timing accuracy.

The original diagnostic, test configuration and scripts are [Apache-2.0](../../LICENSE). The [SDK terms](../../docs/licensing.md#local-builds) apply separately.

If one board fails, compare the earliest mismatched sample with the previous observation and check the pin and polarity in the panel. An idle D6 suggests checking startup and timer configuration before changing the ADC thresholds.
