# SPDX-License-Identifier: Apache-2.0
# Run from a prepared source root with MSYS2 UCRT64 bin on PATH.
$ErrorActionPreference = "Stop"
if ((Resolve-Path .).Path -ne (Split-Path $PSScriptRoot)) { throw "Run from the source root" }
function Invoke-CheckedTool {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE) { throw "$Program exited with $LASTEXITCODE" }
}
& {
    $env:CARGO_HOME = "$PWD/.deps/cargo"
    $env:CARGO_TARGET_DIR = "$PWD/out/gnu"
    $env:DAISY_RC = (Get-Command windres.exe).Source
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = (Get-Command gcc.exe).Source
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "--remap-path-prefix=$HOME=local", "--remap-path-prefix=$PWD=seedbench",
        "-Clink-self-contained=no", "-Cstrip=symbols"
    ) -join [char]31
    foreach ($project in "timing", "study31/model", "desktop-native") {
        $opts = @("build","--manifest-path","$project/Cargo.toml",
            "--target","x86_64-pc-windows-gnu","--release","--locked")
        if ($project -eq "desktop-native") { $opts += @("--features","bundled") }
        Invoke-CheckedTool cargo $opts
    }
    Invoke-CheckedTool python @("examples/minimal/build.py")
    Invoke-CheckedTool g++.exe @("-std=c++17","-O2","-s","-static","-static-libgcc",
        "-static-libstdc++","-DUNICODE","-D_UNICODE","-shared","-Wall","-Wextra",
        "-Wl,--dynamicbase,--nxcompat,--no-insert-timestamp","-o","out/windows/SeedAudio33.dll",
        "native33/device.cpp","-lole32","-lavrt","-luuid")
    Invoke-CheckedTool python @("distribution/windows_setup.py","all")
}
