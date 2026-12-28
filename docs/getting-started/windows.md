# Install SeedBench on Windows

SeedBench 0.1.0-alpha.2 is an unsigned developer alpha for **Windows 11 x64**. It runs ARM firmware on a virtual Daisy Seed. You can try the included demos without connecting a board, enabling a microphone or installing developer tools.

1. Download `SeedBench-0.1.0-alpha.2-Setup-x64.exe` and `SHA256SUMS.txt` from the [GitHub releases page](https://github.com/aycow/seedbench/releases). The installer is about 12.5 MiB. Keep at least 500 MiB free on the destination drive and additional room for temporary files.
2. Windows may identify an unknown publisher. Check the repository and file name. To compare the SHA-256 value, open PowerShell in the download folder and run `Get-FileHash .\SeedBench-0.1.0-alpha.2-Setup-x64.exe`. Stop if the hash differs. Respect your organization’s security settings.
3. Open the installer, select **Review versions and licenses**, and read the [download terms](../../distribution/notices/upstream.txt). SoftFloat 2b requires accepting responsibility for losses and effective indemnification for customer or client losses. Only continue if you can meet those conditions.
4. Use the suggested per-user folder and choose **Install**. Stay online while setup downloads and verifies about 124 MiB from Renode on GitHub, Python.org and PyPI. No administrator rights are needed.
5. Launch SeedBench and choose **Explore Gain & Bypass**. Wait for **Ready**, press **F5** and watch the Signal LED. **F7** lowers Gain to zero and **F8** raises it. **F6** stops the firmware.
6. Open **Audio**, select **Render** and then **Export** to write a WAV. To inspect the demo in **Performance**, use **Original trace capture**. State-aware timing estimates require a supported 400 MHz Seed3 program.

The installed examples, virtual electronics, file rendering and local analysis work offline. Use trusted firmware only. Keep your projects outside the installation folder.

## Optional monitoring

Live input is experimental. Use headphones at low volume, disconnect external speakers and begin muted. In **Audio setup**, check the selected devices and routing. Leave output protection enabled. Dropouts and abrupt cuts during emergency mute or device recovery are possible. No physical round-trip delay is guaranteed.

## Repair, upgrade or remove

Close SeedBench and wait for its workers to exit. Rerun setup in the same location to repair or upgrade. This can require another download. To uninstall, open **Windows Settings → Apps → Installed apps**, choose **SeedBench** and select **Uninstall**. Keep your projects and settings backed up. Per-user data under `%LOCALAPPDATA%\SeedBench` is retained. If an installation was interrupted, preserve any `.previous` and `.incoming` folders before recovery. See `First_steps.md` in the installation folder.

For custom firmware and development, see [building from source](../development/building.md).
