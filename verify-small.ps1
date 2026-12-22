# Check the default emulator, physical bridge and dedicated ARM image offline.
[CmdletBinding()]
param(
    [string]$Profile = 'dma',
    [switch]$SavePreviews
)

$ErrorActionPreference = 'Stop'
$build = Join-Path $PSScriptRoot 'build.ps1'
function Invoke-LabTest {
    & $build test --locked --offline @args
    if ($LASTEXITCODE -ne 0) { throw "Verification failed in $args" }
}

$original = @{}
foreach ($key in 'RF_SMALL_MIDI', 'RF_EXPORT_SMALL_MIDI', 'RF_BANK_DISPLAY', 'RF_SMALL_PREVIEWS') {
    $original[$key] = [Environment]::GetEnvironmentVariable($key)
}
try {
    $env:RF_BANK_DISPLAY = '0'
    $env:RF_EXPORT_SMALL_MIDI = '0'
    $env:RF_SMALL_MIDI = '0'
    $env:RF_SMALL_PREVIEWS = if ($SavePreviews) { '1' } else { '0' }
    Invoke-LabTest --lib
    Invoke-LabTest --manifest-path tools/small-midi/Cargo.toml

    # The normal USB tests require the default image. The SMALL replay
    # deliberately boots a different image with its own descriptor set.
    $env:RF_SMALL_MIDI = $Profile
    Invoke-LabTest --features private-usb-test --lib verify_small_midi_display '--' --ignored --nocapture
} finally {
    foreach ($key in $original.Keys) {
        [Environment]::SetEnvironmentVariable($key, $original[$key])
    }
}
