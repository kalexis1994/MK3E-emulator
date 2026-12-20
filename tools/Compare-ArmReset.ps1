# Local replay of pinned inputs. No connected device access.
param([switch]$IncludeCandidate)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$dest = New-Item -ItemType Directory -Force -Path "$root\out\ghidra\arm-reset"
$base = "$env:LOCALAPPDATA\Programs\KeyLab-Analysis"
$headless = "$base\ghidra_12.2_PUBLIC\support\analyzeHeadless.bat"
$jdk = "$base\jdk-25.0.5.1+2"
$previousJava = $env:JAVA_HOME
$previousPath = $env:Path
try {
    $env:JAVA_HOME = $jdk
    $env:Path = "$jdk\bin;$previousPath"
    $inputs = @('trial','stock')
    if ($IncludeCandidate) { $inputs += 'candidate' }
    foreach ($name in $inputs) {
        $file = "$root\out\bank-display\probe.elf"
        if ($name -eq 'candidate') { $file = "$root\out\bank-display-candidate\probe.elf" }
        $loader = @()
        if ($name -eq 'stock') {
            $file = "$root\out\stock-history\Keylab_Essential_3__1_2_1.kle3"
            $loader = @('-loader','BinaryLoader')
        }
        $project = 'Reset' + [guid]::NewGuid().ToString('N')
        $log = "$dest\$name.log"
        & $headless $dest.FullName $project -readOnly -import $file @loader -processor ARM:LE:32:Cortex -noanalysis -scriptPath "$PSScriptRoot\ghidra" -postScript ResetComparison.java $dest.FullName -max-cpu 2 *> $log
        $hash = (Get-FileHash -LiteralPath $file).Hash
        if ($LASTEXITCODE -or !(Select-String -LiteralPath $log -SimpleMatch "Compared reset $name $hash" -Quiet)) {
            throw "Missing fresh $name comparison. See $log"
        }
        Get-Content -Raw "$dest\$name-startup.json" | ConvertFrom-Json | Select-Object reset_vector,checkpoint,data_start,data_end,bss_start,bss_end
    }
} finally {
    $env:JAVA_HOME = $previousJava
    $env:Path = $previousPath
}
