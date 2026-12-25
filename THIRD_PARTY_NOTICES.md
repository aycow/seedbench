# Third-party software and assets

SeedBench is an independent community project with no affiliation, sponsorship or endorsement by Electrosmith or Antmicro. Product names and trademarks belong to their respective owners and identify compatibility. Read [licensing and scope](docs/licensing.md) before reusing or contributing material.

## What a source checkout contains

The [project license](LICENSE) covers original SeedBench contributions. Keep [NOTICE](NOTICE) and the credits below for upstream material. Documentation and screenshots describe independently developed software and do not transfer ownership of the products, names or typefaces shown.

- Models, demonstration source and rendered controls. See the [hardware artwork register](hardware-assets/PROVENANCE.md) for references and limitations. The Python scene generators are the editable source. No vendor photographs, reference PDFs or board CAD are required in the release.
- A native Rust UI using egui and wgpu, a Rust timing tool and Python orchestration. The Cargo manifests and lockfiles identify Windows and other platform dependencies. The Tauri fallback has its own Cargo and npm lockfiles. Its React, Tauri, icon and font packages are obtained separately.
- Build, test and setup recipes. Public repositories and package managers supply third-party software separately. Reference data, dependency declarations, SHA-256 values and upstream license notices retain their original terms. The notice excerpts under `distribution/notices` include upstream translator and SoftFloat notices. The [compatibility index](compatibility/pins.json) identifies upstream firmware and SDK revisions by repository and commit. [Test controls](compatibility/fixtures.py) use pin assignments from those boards. The external programs and libraries are absent. Obtain them only under their applicable terms.

## Platform and model attribution

Preserve these upstream notices and the MIT grant below when copying the corresponding definitions. The upstream terms are in the pinned [Renode license](https://github.com/renode/renode/blob/e91f8232b77f0b73d8f0804da6d2b231be4af046/LICENSE) and [Infrastructure license](https://github.com/renode/renode-infrastructure/blob/137582ff0564c25f0bf3ea24870018c87a66f88c/LICENSE). The changes listed here describe the current implementation.

- [H750Adc.cs](peripherals/H750Adc.cs) follows the [STM32H7 ADC configuration](https://github.com/renode/renode-infrastructure/blob/137582ff0564c25f0bf3ea24870018c87a66f88c/src/Emulator/Peripherals/Peripherals/Analog/STM32H7_ADC.cs) in Renode Infrastructure. The H750 variant exposes 20 channels and uses explicit DMA arguments. Copyright (c) 2010-2026 Antmicro.
- [seed-common.repl](platforms/seed-common.repl) shares common configuration with [Renode's STM32H7 platform](https://github.com/renode/renode/blob/e91f8232b77f0b73d8f0804da6d2b231be4af046/platforms/cpus/stm32h7.repl). It adapts the memory map, device choices and wiring for the two H750 profiles. [controls.repl](platforms/controls.repl) uses the same ADC12 bus address, clock registration and voltage with a local ADC model and sampling frequency. Copyright (c) Antmicro &lt;www.antmicro.com&gt;.
- The [additional credits](distribution/notices/additional-credits.txt) include the MIT grant, TFTP credits and font notices used in the Windows packaging recipe. Upstream licensing excerpts in [the translator register](distribution/notices/tlib-headers.txt) remain under their original terms. Source recipients receive no emulator, toolchain, SDK or compiled example here.

## Interfaces and artwork

- Original native icons are drawn in [design.rs](desktop-native/src/design.rs). The SeedBench logo and wordmark are original vector artwork. The procedural boards use descriptive part names and independently drawn geometry. Manufacturer drawings and pinouts listed in the artwork register are reference works owned by their respective authors.
- The native interface uses egui and can read system fonts such as Segoe UI on Windows. Its fallback fonts are credited in [additional credits](distribution/notices/additional-credits.txt). No standalone font is included here. Screenshots show rendered text.
- The optional web interface imports [Lucide React 0.577.0](https://github.com/lucide-icons/lucide/blob/0.577.0/LICENSE). Keep the ISC notice for Lucide Contributors and the MIT notice for Feather-derived work by Cole Bemis when supplying those icons. Its Inter and JetBrains Mono fonts use the SIL Open Font License 1.1. The [npm lockfile](desktop/package-lock.json) identifies the packages. Their source and font data are separate downloads.

## Separately acquired dependencies and internal packaging

The repository supplies no Windows application bundle. For private packaging builds, use `THIRD_PARTY_NOTICES.txt` and `DEPENDENCIES.md` in the generated application directory for versioned component references. Retain `licenses/`, `runtime/renode/licenses/`, `runtime/python/LICENSE.txt` and the SPDX document accompanying the release. The internal Windows catalog distinguishes build inputs from runtime packages. The text below summarizes significant inputs. It cannot replace the complete license texts.

| Component | Provenance and terms |
|---|---|
| [Renode](https://github.com/renode/renode/tree/e91f8232b77f0b73d8f0804da6d2b231be4af046) and [Infrastructure](https://github.com/renode/renode-infrastructure/tree/137582ff0564c25f0bf3ea24870018c87a66f88c) | MIT. Copyright Antmicro and respective contributors, including Realtime Embedded where identified. Subcomponents keep separate terms. |
| [ARM translator](https://github.com/antmicro/tlib/tree/c04522a9c886ba743c77a86b0c879103a2ef46d0) | QEMU-derived work, Fabrice Bellard and contributors. LGPL, TCG and SoftFloat file notices include additional grants and conditions from John Hauser and the Regents of the University of California. Preserve tlib, TCG, LLVM and separate translator headers. |
| [libtftp](https://github.com/antmicro/InpliTftpServer/blob/2a4877dce99fd7a30b85b5bf217c631538cd7086/libtftp/TftpServer.cs) | BSD-3-Clause. Copyright 2018 Telenor Inpli AS Norway. Modified 2020 Antmicro. Project metadata also identifies 2019 Telenor AS. Preserve the additional credits and the InpliTftpServer terms. |
| Managed libraries | GtkSharp family, PacketDotNet and NetMQ carry library copyleft terms. NetMQ includes a special exception. AsyncIO and NaCl.Net carry MPL terms. Source availability and relinking rights require separate attention. |
| [Python 3.14.0](https://www.python.org/downloads/release/python-3140/), [Capstone 5.0.6](https://github.com/capstone-engine/capstone/tree/5.0.6) | Python Software Foundation and contributors, standard library and extension notices. Capstone contributors and LLVM authors, BSD and LLVM notices. The M68K decoder also includes Karl Stenerud’s MUSASHI code under MIT. Preserve Python’s embedded distribution notices, the Capstone texts and the [M68K notice](distribution/notices/additional-credits.txt). |
| [.NET](https://github.com/dotnet/runtime/tree/v10.0.14) | .NET Foundation and contributors, MIT with third-party notices. Windows SDK, Microsoft runtime and SQL client SNI terms must be handled separately. |
| [GNU Arm Embedded](https://developer.arm.com/downloads/-/gnu-rm) | GPL binutils executables. Keep corresponding source, scripts, notices and the exact build recipe. Firmware runtime libraries have separate grants and exceptions. |
| [libDaisy](https://github.com/daisyaudio/libDaisy/tree/9498417add4a4c76bc10737d5e9f43750a4da639) | Copyright 2019 Electrosmith, MIT. Binary examples use separate ST, Arm CMSIS and toolchain inputs. Preserve the 2017 STMicroelectronics BSD notice and applicable Apache notices. Historical USB middleware has additional restrictions. |
| [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono/tree/v2.304), [egui](https://github.com/emilk/egui) | Optional JetBrains Mono for development uses SIL OFL 1.1. The native default-font build embeds Hack Regular, Ubuntu Light, Noto Emoji Regular and emoji-icon-font. Preserve their distinct notices and grants. System fonts remain on the host. |
| [NSIS](https://nsis.sourceforge.io/License) | Upstream 3.13, Copyright (C) 1999-2026 Contributors. The installer and uninstaller recipe selects zlib. Preserve plugin exceptions and check any change of compression module. |

The optional development audio adapter uses sounddevice, CFFI and [PortAudio](https://www.portaudio.com/license.html). These packages are separate from this native Windows build. External test inputs keep their own licenses. No rights in user-supplied firmware or recordings are claimed.

## MIT text for the MIT works identified above

Copyright (c) Antmicro &lt;www.antmicro.com&gt;

Copyright (c) 2010-2026 Antmicro

Copyright (c) 2019 Electrosmith

Copyright (c) .NET Foundation and Contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
