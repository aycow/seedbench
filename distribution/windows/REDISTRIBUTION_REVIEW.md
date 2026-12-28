# Windows distribution review

SeedBench 0.1.0-alpha.2 is an unsigned developer alpha. Eligible original work is under Apache-2.0. See licenses/LICENSE and licenses/NOTICE, DEPENDENCIES.md, THIRD_PARTY_NOTICES.txt and licenses/upstream.txt. Review the SoftFloat 2b use conditions before running ARM firmware.

Setup contains the native desktop, SeedAudio33.dll, both timing executables, the installer helper, Python source, peripheral models, five original example images and notices. The three verified archives are supplied by their upstreams or by the recipient. Installation extracts a headless subset. PacketDotNet.dll, Microsoft.Windows.SDK.NET.dll, WinRT.Runtime.dll, sni.dll and System.Data.SqlClient.dll are intentionally omitted. References to those packages in the original upstream graph and notices document their provenance. General Ethernet packet inspection is outside the supported audio board profiles. No GNU toolchain, libDaisy or ST examples ship in this build.

## Source and replacement

The source tree contains distribution/Acquire.cs, distribution/setup.nsi, distribution/bootstrap.py and the Windows packaging scripts. Consult the locked manifests and individual entries in DEPENDENCIES.md for dependency sources. Example code is also under licenses/minimal. NSIS 3.13 source is available from https://sourceforge.net/projects/nsis/files/NSIS%203/3.13/. Preserve the Rust library report and file-level exceptions under licenses/rust.

For private experiments, close the application and work on a separate copy. The runtime uses ordinary files in runtime/renode, runtime/python and runtime/vendor. The manifest detects changes. Rebuild from source with the chosen compatible versions and regenerate the inventory and hashes. Keep upstream notices and preserve modification and debugging rights. A replacement is not qualified by the tests of the original version. Do not overwrite a working installation or disable signature or integrity checks.

## Open issues

No complete corresponding-source offer for the reconstructed installation is made. The ARM translator includes mixed terms. Confirm the SoftFloat conditions, upstream acquisition and local runtime placement, managed copyleft and replacement requirements, and the treatment of Microsoft runtime files before redistributing. Do not redistribute the vendor archives, a dependency cache, or an installed tree based on this review. GNU compiler tools remain developer inputs. The GNU Windows build links support objects from MinGW-w64 and GCC. See the complete notices and GCC Runtime Library Exception in licenses/native. Preserve those files together with the programs. Credentials and signing keys must stay outside this project.

The project owner authorized this installer with the SoftFloat interpretation unresolved. The responsibility and indemnification conditions in licenses/upstream.txt apply. No legal clearance is implied. See https://github.com/aycow/seedbench/tree/v0.1.0-alpha.2 for the matching SeedBench source.
