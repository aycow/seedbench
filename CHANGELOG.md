# Changelog

## v0.1.0-alpha.2

- Install on Windows 11 x64 without administrator rights. Setup verifies upstream downloads and includes five original ARM demos.

- Pan from empty Workbench space and inspect long labels in compact layouts.
- Preview audio and try opt-in Windows instrument monitoring with smoothed level and mix controls.
- Explore sampled callbacks and experimental calibrated estimates for supported Seed3 workloads.

## v0.1.0-alpha.1

Initial experimental developer alpha for Windows 11 x64. This is a source release. Build the examples locally or bring a trusted ELF.

- Run selected Daisy Seed ARM programs through Renode on Seed3 and Seed2 DFM profiles.
- Wire virtual controls and LEDs, save projects and replay recorded input changes.
- Render stereo PCM16 WAV files and inspect waveforms, spectra and levels.
- Inspect ELF memory regions, symbols, interrupt activity, peripheral registers and instruction profiles.
- Capture a bounded trace for offline pipeline, cache and DMA analysis with SeedTiming.
- Build the native desktop and analyzer independently of the example firmware SDK.

## Known limitations

USB and full bootloader execution are unsupported. Some images need peripherals outside the modeled set. Streaming can fall behind and startup can stall under load. Timing estimates lack physical calibration. See [compatibility](docs/compatibility/limitations.md) and [troubleshooting](docs/getting-started/troubleshooting.md).
