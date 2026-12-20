# Run offline against the pinned update cache. Never launch MCC or access a device.
[CmdletBinding()]
param(
    [switch]$SaveProject,
    [ValidatePattern('^[a-zA-Z0-9_-]+$')]
    [string]$ProjectName = 'KLE3-Catalog',
    [switch]$IncludeMccStatus,
    [switch]$IncludeResetExtent,
    [string]$Ghidra = "$env:LOCALAPPDATA\Programs\KeyLab-Analysis\ghidra_12.2_PUBLIC",
    [string]$Jdk = "$env:LOCALAPPDATA\Programs\KeyLab-Analysis\jdk-25.0.5.1+2"
)
$ErrorActionPreference = 'Stop'
$lab = Split-Path -Parent $PSScriptRoot
$dest = New-Item -ItemType Directory -Force -Path "$lab\out\ghidra"
$catalog = New-Item -ItemType Directory -Force -Path "$dest\catalog"
$headless = Join-Path $Ghidra 'support\analyzeHeadless.bat'
$scripts = Join-Path $PSScriptRoot 'ghidra'
$run = [Guid]::NewGuid().ToString('N')
$project = "Catalog$run"
$options = @('-readOnly')
if ($SaveProject) {
    $project = $ProjectName
    $options = @()
    if ((Test-Path "$dest\$project.gpr") -or (Test-Path "$dest\$project.rep")) {
        throw 'Saved project already exists. Omit -SaveProject to repeat the checks.'
    }
}

& python "$PSScriptRoot\stock_history.py"
if ($LASTEXITCODE) { throw 'Reference check failed' }
$history = Get-Content -Raw "$lab\out\stock-history.json" | ConvertFrom-Json
$files = foreach ($row in $history.releases) {
    Join-Path "$lab\out\stock-history" (Split-Path -Leaf $row.url)
}
$oldJava = $env:JAVA_HOME
$oldPath = $env:Path
try {
    $env:JAVA_HOME = $Jdk
    $env:Path = "$Jdk\bin;$oldPath"
    $log = "$dest\catalog.log"
    & $headless $dest.FullName $project @options -import @files -loader BinaryLoader -processor DATA:LE:64:default -noanalysis -scriptPath $scripts -postScript Kle3Catalog.java $lab $catalog.FullName -max-cpu 2 *> $log
    if ($LASTEXITCODE -or (Select-String -LiteralPath $log -Pattern '^ERROR' -Quiet)) { throw "Check $log" }
    $results = foreach ($row in $history.releases) {
        $v = $row.version
        if (!(Select-String -LiteralPath $log -SimpleMatch "Mapped reference $v $($row.zip_sha256)" -Quiet)) {
            throw "Missing Ghidra result for $v. Check $log"
        }
        $leaf = Split-Path -Leaf $row.url
        if ($SaveProject -and !(Select-String -LiteralPath $log -SimpleMatch "Save succeeded for: /$leaf " -Quiet)) {
            throw "Missing saved program for $v. Check $log"
        }
        $data = Get-Content -Raw "$catalog\$v.json" | ConvertFrom-Json
        $member = @($data.entries | Where-Object product -EQ 652)
        if ($data.zip_sha256 -ne $row.zip_sha256 -or $data.unassigned_container_bytes -ne 0 -or
            $member.Count -ne 1 -or $member[0].file -ne $row.member_61 -or
            $member[0].prefix_bytes_from_vectors -ne 64 -or
            ('0x{0:X4}' -f $member[0].header_0a_0b.as_u16_le) -ne $row.opaque_0a -or
            $member[0].vector_table_candidates -ne 1 -or
            ($member[0].end_exclusive - $member[0].application) -ne $row.application_bytes) {
            throw "Inconsistent package map for $v"
        }
        [pscustomobject]@{
            Version = $v
            PrefixBytes = $member[0].prefix_bytes_from_vectors
            Bytes0A0B = $member[0].header_0a_0b.bytes_hex
            Device = $member[0].bcdDevice
            NormalConfigOffset = $member[0].normal_configuration - $member[0].application
            UpdateConfigMatches = $member[0].update_configuration_exact
            UpdateDeviceMatches = $member[0].update_device_exact
        }
    }
    $results | Format-Table
    if ($IncludeResetExtent) {
        $log = "$dest\reset-extent.log"
        & $headless $dest.FullName "Reset$run" -readOnly -import @files -loader BinaryLoader -processor ARM:LE:32:Cortex -noanalysis -scriptPath $scripts -postScript Kle3ResetExtent.java $catalog.FullName -max-cpu 2 *> $log
        if ($LASTEXITCODE -or (Select-String -LiteralPath $log -Pattern '^ERROR' -Quiet)) { throw "Check $log" }
        foreach ($row in $history.releases) {
            if (!(Select-String -LiteralPath $log -SimpleMatch "Verified startup extent $($row.version) $($row.zip_sha256)" -Quiet)) {
                throw "Missing startup result for $($row.version). Check $log"
            }
        }
    }
    if ($IncludeMccStatus) {
        $programs = (New-Object -ComObject Scripting.FileSystemObject).GetFolder(${env:ProgramFiles(x86)}).ShortPath
        $mcc = Join-Path $programs 'Arturia\MIDI Control Center\MIDI Control Center.exe'
        $log = "$dest\mcc-status.log"
        & $headless $dest.FullName "Status$run" -readOnly -import $mcc -noanalysis -scriptPath $scripts -postScript MccStatus.java $dest.FullName -max-cpu 2 *> $log
        if ($LASTEXITCODE -or !(Select-String -LiteralPath $log -SimpleMatch 'MCC status groups written' -Quiet)) {
            throw "Missing MCC report. Check $log"
        }
        $status = Get-Content -Raw "$dest\mcc-status.json" | ConvertFrom-Json
        if ($status.sha256 -ne (Get-FileHash -LiteralPath $mcc).Hash) { throw 'MCC version mismatch' }
        if ($status.strings_not_found.Count) { throw 'Missing expected MCC status messages' }
        if (!$status.startup_observations.conditional_host_wait) { throw 'Missing host UI analysis' }
        if (Test-Path "$lab\out\private-usb\native-lcd.json") {
            & python "$PSScriptRoot\mcc_compatibility.py"
            if ($LASTEXITCODE) { throw 'MCC profile comparison failed' }
        }
        Write-Output "MCC message references in $dest\mcc-status.json"
    }
} finally {
    $env:JAVA_HOME = $oldJava
    $env:Path = $oldPath
}
