# Windows distribution review

SeedBench 0.1.0-alpha.1 is an unsigned, internal evaluation build. Original contributions use Apache-2.0. Public distribution of these Windows packages remains on hold. Keep the component notices, licenses folder, embedded Python license and Renode notices with the application.

The component index lists the native frontend and analyzer inputs, managed runtime graph, firmware build inputs and installer dependencies. A Cargo dependency can supply macros or build logic without contributing runtime code. A staged runtime file may be used only for a particular failure mode. The SPDX declarations are provisional where a package contains multiple grants. An absent conclusion means further review is needed.

## Before binary distribution

- Arrange corresponding source for the exact GNU Arm binutils including modifications, build scripts and instructions. Check the GCC runtime exception and individual newlib and libgloss notices in Arm-toolchain.txt for linked firmware objects.
- Address Renode’s tlib translator, TCG and SoftFloat notices, LGPL libraries, MPL files and exceptions. Verify replacement, modification and debugging rights. Preserve the pinned Capstone and LLVM notices, font licenses and any required attribution.
- Review the Windows SDK, VC runtime, SNI and other Microsoft-specific terms. The SDK DLLs and CRT have separate conditions. Refer to microsoft.txt under licenses. Verify downstream terms and software rights before sharing.
- Inspect every example link map. Distributed demos use default handlers for unused OTG interrupts to exclude ST USB middleware. Avoid substituting a historical or externally supplied example without a new review. Keep driver, CMSIS, libDaisy and startup notices. No physical device was tested.
- Verify the upstream NSIS 3.13 installer, uninstaller and plugins. This recipe selects solid zlib. The full upstream COPYING file describes additional compression options that the installer does not use. Approve artwork rights and name usage separately.

The first-party sources and this notice cannot meet all of those obligations alone. This is an independent project with no endorsement by the board or emulator developers.
