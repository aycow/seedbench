# CI helper. The verified archive stays in runner temp. Only Make goes on PATH.
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_PATH -or -not $env:RUNNER_TEMP) { throw 'Requires an Actions runner' }
$source = 'https://github.com/xpack-dev-tools/windows-build-tools-xpack/releases/download/v4.4.1-3/xpack-windows-build-tools-4.4.1-3-win32-x64.zip'
$sha = '113d4dfdbbc56dc9b865c9f75d38cd0da82f0d7094187e6f7a803fe6eef1d218'
$work = Join-Path $env:RUNNER_TEMP ([guid]::NewGuid().ToString())
$null = New-Item -ItemType Directory -Path "$work\bin"
Invoke-WebRequest -Uri $source -OutFile "$work\tools.zip"
if ((Get-FileHash -LiteralPath "$work\tools.zip" -Algorithm SHA256).Hash -ne $sha) {
    throw 'Unexpected xPack archive'
}
Expand-Archive -LiteralPath "$work\tools.zip" -DestinationPath "$work\tools"
Copy-Item -LiteralPath "$work\tools\xpack-windows-build-tools-4.4.1-3\bin\make.exe" -Destination "$work\bin"
& "$work\bin\make.exe" --version
if ($LASTEXITCODE) { throw 'GNU Make is unavailable' }
Add-Content -LiteralPath $env:GITHUB_PATH -Value "$work\bin" -Encoding utf8
