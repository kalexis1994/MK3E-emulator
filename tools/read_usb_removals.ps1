# Read Kernel-PnP removal events in the supplied historical observation windows.
# Keep device instance paths, serial numbers and absolute times out of the output.
$ErrorActionPreference = 'Stop'
$windows = [Console]::In.ReadToEnd() | ConvertFrom-Json -AsHashtable
$channel = 'Microsoft-Windows-Kernel-PnP/Device Management'
$result = @{}
foreach ($name in $windows.Keys) {
    $window = $windows[$name]
    $start = [DateTimeOffset]::UnixEpoch.AddTicks([long]$window.start_us * 10)
    $end = $start.AddTicks([long]$window.duration_us * 10)
    $from = $start.UtcDateTime.ToString('o')
    $until = $end.UtcDateTime.ToString('o')
    $filter = "*[System[Provider[@Name='Microsoft-Windows-Kernel-PnP'] and EventID=1010 and TimeCreated[@SystemTime >= '$from' and @SystemTime <= '$until']]]"
    try {
        $events = @(Get-WinEvent -LogName $channel -FilterXPath $filter -Oldest)
    } catch {
        if ($_.FullyQualifiedErrorId -notlike 'NoMatchingEventsFound,*') { throw }
        $events = @()
    }
    $result[$name] = @(foreach ($event in $events) {
        $fields = ([xml]$event.ToXml()).Event.EventData.Data
        $device = ($fields | Where-Object Name -eq 'DeviceInstanceId').'#text'
        if (!$device) { throw 'Missing removal identity field' }
        if ($device -notmatch '^USB\\(VID_1C75&PID_028C|VID_1209&PID_0001)\\') { continue }
        $family = if ($Matches[1] -eq 'VID_1C75&PID_028C') { 'keylab' } else { 'shared_lab' }
        $count = [int]($fields | Where-Object Name -eq 'DeviceCount').'#text'
        if ($count -lt 1) { throw 'Missing removal count' }
        [pscustomobject]@{
            offset_us = [long](($event.TimeCreated.ToUniversalTime() - $start.UtcDateTime).Ticks / 10)
            family = $family
            device_count = $count
        }
    })
}
$result | ConvertTo-Json -Depth 4 -Compress
