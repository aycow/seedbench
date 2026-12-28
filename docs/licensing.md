# Licensing and scope

## Project code

SeedBench contributors license their original work under the [Apache License, Version 2.0](../LICENSE) (`Apache-2.0`). You may use, modify and distribute it, including commercially, subject to that license. When redistributing, include the license, preserve applicable notices and attribution from [NOTICE](../NOTICE), and mark modified files prominently. Read [section 4](https://www.apache.org/licenses/LICENSE-2.0) for the exact requirements.

## What is included

| Material | Scope |
|---|---|
| Desktop, timing analyzer, Python host, original device models, tests, scripts, documentation and configuration | Apache-2.0 for original contributions. |
| H750 ADC and STM32H7 platform mappings | The portions adapted from Renode and Renode Infrastructure remain MIT. Preserve the [upstream credits and grant](../THIRD_PARTY_NOTICES.md). Apache-2.0 covers the distinct original additions. |
| Firmware and [example projects](../examples/README.md) | Apache-2.0 covers original example source, recipes and panel configurations. Linked libraries and external build inputs have their own terms. |
| [Hardware artwork](../hardware-assets/PROVENANCE.md), native interface drawings, SeedBench artwork and screenshots | Apache-2.0 covers our original geometry, scene generators, rendered layers, icons, designs and documentation captures. Reference material, typefaces, third-party marks and underlying product rights remain separate. |
| License texts, upstream excerpts, package metadata and generated locks | Preserve each source's notices. A listed dependency retains its license even where a project script downloads or invokes it. |

## Local builds

Follow the [build guide](development/building.md) to obtain the pinned developer tools and dependencies. The source tree includes recipes for Renode, GNU Arm tools, Python packages and Rust crates. Those components come from their own providers. Blender is optional for [artwork regeneration](../hardware-assets/README.md).

To compile the supplied examples, first review the terms for libDaisy and its dependencies, including the ST USB [Device license](https://github.com/STMicroelectronics/stm32-mw-usb-device/blob/7b5e6886d2f11ad15d2b46364e8a96984358f639/LICENSE.md) and [Host header](https://github.com/daisyaudio/libDaisy/blob/9498417add4a4c76bc10737d5e9f43750a4da639/Middlewares/ST/STM32_USB_Host_Library/Core/Inc/usbh_def.h). These identify SLA0044 restrictions. Check that you may acquire and use those inputs for your intended purpose, including emulation, even if link-time removal omits USB routines. You can instead open a compatible ELF you have permission to run.

SeedBench claims no ownership of your firmware, projects or audio. Keep the licenses for your source, linked libraries, startup code, runtime and assets in mind when sharing a build. A local build can include third-party material absent from this repository. The Windows installer downloads three upstream archives under their own terms. Read the [runtime conditions](../distribution/notices/upstream.txt), including the SoftFloat responsibility warning, and the [distribution notes](../distribution/notices/redistribution.md).

## Contributions

Submit only work you have authority to contribute. Under [section 5 of Apache-2.0](../LICENSE), intentional contributions for inclusion use the project license unless you explicitly state otherwise or a separate agreement applies. Discuss any exception before inclusion and identify outside material and its terms in the review. See [Contributing](../CONTRIBUTING.md).

## Project identity

SeedBench is an independent project with no affiliation, sponsorship or endorsement by Electrosmith or Antmicro. References to Daisy Seed and Renode identify the hardware and emulator. Product names and trademarks belong to their respective owners. The copyright license gives no general permission to use another party's name, logo or marks. See [section 6](../LICENSE).
