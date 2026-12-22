$ErrorActionPreference = "Stop"
if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot 'firmware/build_support/native_image.rs'))) {
    throw 'Missing firmware sources. Run git submodule update --init --recursive in the emulator checkout.'
}
$labDirectory = Join-Path $env:LOCALAPPDATA "keylab61-lab"
$buildTools = Join-Path $labDirectory "build-tools"
# A subsequent Desktop build in this shell must keep its own target and SDK.
$previousEnvironment = @{}
foreach ($variable in 'LIBCLANG_PATH', 'CARGO_TARGET_DIR', 'Path', 'CMAKE_TOOLCHAIN_FILE') {
    $previousEnvironment[$variable] = [Environment]::GetEnvironmentVariable($variable)
}
Push-Location $PSScriptRoot
try {
    $env:LIBCLANG_PATH = Join-Path $buildTools "clang\native"
    $env:CARGO_TARGET_DIR = Join-Path $labDirectory "target"
    $env:Path = "$(Join-Path $buildTools 'bin');$env:Path"
    if (!(Test-Path "$env:LIBCLANG_PATH\libclang.dll") -or !(Test-Path "$buildTools\bin\ninja.exe")) {
        python -m pip install --disable-pip-version-check --target $buildTools libclang==18.1.1 ninja==1.11.1.4
        if ($LASTEXITCODE) { exit $LASTEXITCODE }
    }
    $env:CMAKE_TOOLCHAIN_FILE = Join-Path $PSScriptRoot "windows-unicorn.cmake"
    if (!$args.Count) { $args = @("build", "--locked") }
    cargo @args
    exit $LASTEXITCODE
} finally {
    Pop-Location
    foreach ($variable in $previousEnvironment.Keys) {
        [Environment]::SetEnvironmentVariable($variable, $previousEnvironment[$variable])
    }
}
