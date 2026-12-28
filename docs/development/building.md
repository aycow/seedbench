# Build SeedBench on Windows

The desktop build uses Windows PowerShell and Visual Studio C++ x64 tools with the Windows SDK to compile the WASAPI helper locally. It also builds both Rust timing analyzers. No prebuilt helper or installer is included.

Open a fresh source checkout or extract the source ZIP into an empty directory. Run these commands in the repository root from a normal PowerShell session. Use a **short, local, writable ASCII path**. Spaces are supported. Keep the root short, for example 40 characters or fewer. If Arm GCC reports a missing C++ header such as `bits/os_defines.h` despite a verified archive, try a shorter path. The build uses short directory names for the compiler when available. When a Windows checkout contains Unicode characters, SeedBench uses a private subdirectory of the system-provided user temp directory for Renode if that path is ASCII. If neither path is ASCII, Renode's translation library may fail to load even when the desktop compiles. Use an ASCII checkout on a writable drive if necessary. Keep your Windows profile and security settings unchanged.

For your own ELF, follow **Build the application**. For Gain & Bypass, [prepare the example SDK](#build-the-examples) first and use the `--examples` bootstrap. Both routes build the same native desktop and SeedTiming analyzer. Neither needs Tauri, Node.js, Blender, a physical board or an audio device.

## Prerequisites

| Input | What to install or check |
|---|---|
| Operating system | Windows 11 x64 with a DirectX 12 or compatible Vulkan graphics driver |
| Python | 64-bit CPython 3.14 with pip and venv, tested with 3.14.0. Confirm that `python --version` invokes it. |
| Rust | x64 MSVC Rust toolchain, tested with Rust and Cargo 1.98.0. Check `rustc -Vv` for `x86_64-pc-windows-msvc`. |
| Native tools | Visual Studio C++ Build Tools with desktop C++, MSVC linker and Windows SDK including x64 `rc.exe` |
| Utilities | Git for Windows with its Unix utilities, GNU Make, `curl.exe` and `tar.exe` on PATH. Run `make --version` to confirm GNU Make. Tested locally with Make 4.3. |
| Optional inputs | [libDaisy and submodules](#build-the-examples) for compiling examples. Blender and Pillow only for [regenerating the artwork](../../hardware-assets/README.md). 7-Zip only for [package checks](#windows-installer-build). |

Review [licensing and scope](../licensing.md) before obtaining dependencies. Allow 15 GiB free for downloaded dependencies, build directories, tests and packaging. Allow an hour for a first build on a development workstation. These are planning allowances. Tool installation and downloads add time. A development checkout needs no admin privileges once the system prerequisites are installed.

## Build the application

~~~powershell
python scripts/bootstrap.py
python scripts/desktop.py build
python scripts/desktop.py run
~~~

Check each exit status. Bootstrap fetches Renode 1.17.1, GNU Arm Embedded 10-2020-q4-major, nine Python wheels including Capstone 5.0.6 and Windows-specific Cargo inputs. It skips the firmware SDK, firmware images and installer components. Build compiles the Rust desktop and timing analyzer offline with both lockfiles. Run uses the local source tree, including the Python worker, models and artwork. Launch with a trusted [ARM ELF](../getting-started/loading-firmware.md) you have permission to execute.

The local binaries are `out/seedbench/SeedBench.exe` and `out/seedbench/SeedTiming.exe`. Keep them together with the checkout. Use the run helper to put the project's Python environment on the child process search path. Rebuild after changing Rust code. For a baseline test without a firmware SDK run `python scripts/test.py --without-examples`.

## Build the examples

The [example source files](../../examples/README.md) require the pinned libDaisy v8.1.0 checkout. **This is a manual prerequisite.** libDaisy itself contains ST USB Host code, and a submodule includes ST USB Device code. Review the [applicable license information](../licensing.md) before downloading, copying, compiling or emulating these inputs. Use this route only if authorized for the intended purpose. Otherwise use the base build and your own permitted ELF.

1. Place a clean Git checkout of [libDaisy v8.1.0](https://github.com/daisyaudio/libDaisy/tree/9498417add4a4c76bc10737d5e9f43750a4da639) at `.deps/libDaisy`. The full commit must be `9498417add4a4c76bc10737d5e9f43750a4da639`. Keep its Git metadata. A ZIP without submodule checkouts is insufficient.
2. Review the [six submodules](https://github.com/daisyaudio/libDaisy/blob/9498417add4a4c76bc10737d5e9f43750a4da639/.gitmodules) and obtain each exact commit recorded by that checkout at its specified path. With the necessary permissions, a fresh checkout can use `git -C .deps/libDaisy submodule update --init --depth=1`. The project never invokes that acquisition command.
3. Verify the revision with `git -C .deps/libDaisy rev-parse HEAD` and inspect `git -C .deps/libDaisy submodule status`. All six lines should begin with a space. Start without existing build products. The build checks the revision, tracked modifications, submodule initialization, compiler version and ELF load image.
4. Replace the ordinary bootstrap command with `python scripts/bootstrap.py --examples`. This additionally compiles eight example firmware variants. If the application is already built, run the command and restart with `python scripts/desktop.py run`. Otherwise continue with the build and run commands above.
5. Try [Gain & Bypass](../getting-started/first-project.md). For a focused rebuild after editing that example, run `python scripts/build.py controls`. For [integration tests](testing.md), build all eight first.

The examples bind unused OTG vectors to the default handler at link time. Existing user firmware is never rewritten. The local build still uses SDK inputs. Successful linking establishes no permission to distribute the example binaries.

## Downloads and diagnostics

The setup scripts verify the emulator and toolchain archives against embedded SHA-256 values before extraction. Python pins and hashes are in `distribution/requirements-win64.txt` and `distribution/pins.json`. Cargo uses both committed lockfiles. Network access is needed to GitHub and release asset hosts, developer.arm.com and its download hosts, PyPI, files.pythonhosted.org and crates.io. Existing system tool installations and network proxy configuration remain external prerequisites.

The scripts use `.deps/cargo` for Cargo home, `out/cargo` for Rust output, `.deps/dev-python` for the Python environment and `.deps/m20/verify` for locally selected Python packages. pip disables its download cache. Bootstrap can reuse verified archive files and previously fetched Cargo crates in this tree. Use another fresh extraction to prove first-use behavior. Preserve diagnostics before starting over.

If bootstrap reports a name resolution or transfer error, check the failing host, proxy and connectivity, then rerun the command. For an integrity mismatch, compare the expected upstream revision and trusted digest. Never change the digest or disable TLS checks to make a download succeed. A missing Rust linker or `rc.exe` usually means the C++ or SDK prerequisites are incomplete. See [troubleshooting](../getting-started/troubleshooting.md).

## Work on the timing model

The ordinary source build already includes the analyzer. For analyzer-only edits, point Cargo at the checkout caches in a fresh PowerShell session after bootstrap.

~~~powershell
$env:CARGO_HOME = "$PWD\.deps\cargo"
$env:CARGO_TARGET_DIR = "$PWD\out\cargo"
cargo test --offline --locked --manifest-path timing/Cargo.toml
~~~

Run `python scripts/desktop.py build` again before testing the updated analyzer from the desktop. Use the [timing guide](timing-model.md) to compare a fresh run with a replay. See [the test guide](testing.md) for additional emulator checks.

## Windows installer build

Only developers rebuilding setup need these steps. Start in the repository root with the pinned Arm compiler, Python environment and Rust version described above. Use a fresh PowerShell process with 7-Zip, Windows .NET Framework 4.x and MSYS2 UCRT64 GCC, G++ and windres available. Put UCRT64 first on the search path. The release uses the Windows GNU Rust target and the GCC 15.2 runtime. Review the [distribution notes](../../distribution/notices/redistribution.md) before redistributing a build.

~~~powershell
rustup target add x86_64-pc-windows-gnu
$env:PYTHONPATH = "$PWD\.deps\m20\verify"
python scripts/package.py all
~~~

Use an empty `out/windows/release` directory. The [build script](../../distribution/build-windows.ps1) builds the desktop, both timing programs, the WASAPI helper and the five [standalone examples](../../examples/minimal/README.md). The [packager](../../distribution/windows_setup.py) verifies archives, stages the headless runtime and checks the embedded files against the acquisition plan. The executable in `out/windows/release` is the only setup download. Do not distribute the staged application or dependency cache. Compiler metadata, source paths and timestamps can change the output hash.

The Linux headless helper in `scripts/setup.py` fetches tools only. Additional SDK prerequisites apply there too. The [native desktop](../../desktop-native/README.md) targets Windows x64. No Linux or macOS distribution is qualified.
