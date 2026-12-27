[CmdletBinding()]
param([switch]$NegativePoll, [string]$Out = 'out/m33', [string]$QueueDir)
$ErrorActionPreference = 'Stop'
if ([string]::IsNullOrWhiteSpace($QueueDir)) { $QueueDir = $PSScriptRoot }
$vs = & "C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'MSVC x64 tools required' }
$dir = [IO.Path]::GetFullPath((Join-Path (Get-Location) $Out))
$null = [IO.Directory]::CreateDirectory($dir)
$dll = Join-Path $dir 'SeedAudio33.dll'
$q = (Resolve-Path $QueueDir).Path
if (!(Test-Path -LiteralPath (Join-Path $q 'queue.hpp'))) {throw 'Queue header missing'}
$cl = 'call "' + $vs + '\VC\Auxiliary\Build\vcvars64.bat" >nul && cl /nologo /utf-8 /O2 /MT /LD /W4 /EHsc /std:c++17 /DUNICODE /D_UNICODE /guard:cf /I"' + $q + '" "' + $PSScriptRoot + '\device.cpp" /Fo"' + $dir + '\device.obj" /Fe"' + $dll + '" /link /DYNAMICBASE /NXCOMPAT /guard:cf /Brepro /IMPLIB:"' + $dir + '\SeedAudio33.lib" ole32.lib avrt.lib'
if ($NegativePoll) {
    if ($Out -ne 'out/m33/poll') { throw 'Polling test must stay outside production' }
    $cl = $cl.Replace('/DUNICODE','/DSB_NEGATIVE_POLL /DUNICODE')
}
& cmd.exe /d /s /c $cl
if ($LASTEXITCODE) {throw 'Native audio compilation failed'}
# Windows PowerShell launched from a different shell may lack Get-FileHash.
$sha = [System.Security.Cryptography.SHA256]::Create()
try {
    $bytes = [System.IO.File]::ReadAllBytes($dll)
    $hash = [System.BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-', '')
    [PSCustomObject]@{ Algorithm = 'SHA256'; Hash = $hash; Path = $dll }
} finally {
    $sha.Dispose()
}
