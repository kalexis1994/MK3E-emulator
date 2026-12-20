# Local verification only. No firmware packing, device handles or updater execution.
[CmdletBinding()]
param(
    [string]$Ghidra = "$env:LOCALAPPDATA\Programs\KeyLab-Analysis\ghidra_12.2_PUBLIC",
    [string]$Jdk = "$env:LOCALAPPDATA\Programs\KeyLab-Analysis\jdk-25.0.5.1+2"
)
$ErrorActionPreference = 'Stop'
$lab = Split-Path -Parent $PSScriptRoot
$dest = New-Item -ItemType Directory -Force -Path "$lab\out\ghidra"
$headless = Join-Path $Ghidra 'support\analyzeHeadless.bat'
$scripts = Join-Path $PSScriptRoot 'ghidra'
$build = Join-Path $lab 'out\private-usb'
$arm = Join-Path $build 'SMALL-diagnostic-lab.elf'
# Avoid parentheses in the batch launcher's x86 program directory argument.
$programs = (New-Object -ComObject Scripting.FileSystemObject).GetFolder(${env:ProgramFiles(x86)}).ShortPath
$mcc = Join-Path $programs 'Arturia\MIDI Control Center\MIDI Control Center.exe'
$helper = "$env:ProgramData\Arturia\MIDI Control Center\Resources\updater.exe"
$oldJava = $env:JAVA_HOME
$oldPath = $env:Path
$run = [Guid]::NewGuid().ToString('N')
function Invoke-LocalImport {
    param([string]$Name, [string[]]$Inputs, [string[]]$Options)
    $log = Join-Path $dest.FullName "$Name-check.log"
    & $headless $dest.FullName "$Name$run" -readOnly -import @Inputs @Options -scriptPath $scripts -postScript SmallLabAudit.java $dest.FullName -max-cpu 2 *> $log
    if ($LASTEXITCODE) { throw "Ghidra failed. See $log" }
    foreach ($source in $Inputs) {
        $leaf = Split-Path -Leaf $source
        $report = Join-Path $dest.FullName "$leaf.json"
        if (!(Select-String -LiteralPath $log -SimpleMatch "Verified report $leaf.json" -Quiet)) {
            throw "Missing fresh report for $leaf. See $log"
        }
        $data = Get-Content -Raw -LiteralPath $report | ConvertFrom-Json
        if ($data.sha256 -ne (Get-FileHash -LiteralPath $source).Hash) { throw "File mismatch for $leaf" }
        $data
    }
}
try {
    $env:JAVA_HOME = $Jdk
    $env:Path = "$Jdk\bin;$oldPath"
    $elf = Invoke-LocalImport -Name ARM -Inputs @($arm) -Options @('-processor','ARM:LE:32:Cortex')
    $audit = Get-Content -Raw -LiteralPath "$build\package-audit.json" | ConvertFrom-Json
    $identity = Get-Content -Raw -LiteralPath "$build\diagnostic-build.json" | ConvertFrom-Json
    if ($elf.sha256 -ne $identity.elf_sha256 -or $identity.payload_sha256 -ne $audit.native_guest.sha256 -or
        $elf.stack -ne $audit.native_guest.startup.stack -or $elf.vectors.reset.vector -ne $audit.native_guest.startup.reset -or
        $elf.reserved_prefix_mapped -ne $false -or !$audit.native_guest.elf_load_check.exact_flat_match) {
        throw 'ARM report and build evidence differ'
    }
    foreach ($vector in @('reset','systick','usb_irq8')) {
        if (!$elf.vectors.$vector.decoded) { throw "Could not decode $vector" }
    }
    $windows = Invoke-LocalImport -Name Windows -Inputs @($mcc,$helper) -Options @('-noanalysis')
    if ($windows.Count -ne 2) { throw 'Expected two Windows import reports' }
    Write-Output "Verified ARM vectors and Windows import reports under $dest"
} finally {
    $env:JAVA_HOME = $oldJava
    $env:Path = $oldPath
}
