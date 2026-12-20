$ErrorActionPreference = "Stop"
$labDirectory = Join-Path $env:LOCALAPPDATA "keylab61-lab"
$buildTools = Join-Path $labDirectory "build-tools"
$env:LIBCLANG_PATH = Join-Path $buildTools "clang\native"
$env:CARGO_TARGET_DIR = Join-Path $labDirectory "target"
$env:Path = "$(Join-Path $buildTools 'bin');$env:Path"
if (!(Test-Path "$env:LIBCLANG_PATH\libclang.dll") -or !(Test-Path "$buildTools\bin\ninja.exe")) {
    python -m pip install --disable-pip-version-check --target $buildTools libclang==18.1.1 ninja==1.11.1.4
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}
$env:CMAKE_TOOLCHAIN_FILE = Join-Path $PSScriptRoot "windows-unicorn.cmake"
Push-Location $PSScriptRoot
try {
    if (!$args.Count) { $args = @("build", "--locked") }
    cargo @args
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
