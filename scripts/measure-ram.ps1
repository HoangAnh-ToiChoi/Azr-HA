# Samples the running azr.exe for 20 s: private memory (MB) and CPU (%).
# Exit 1 when private memory > 50 MB or CPU > 0.3 %; exit 2 when azr.exe is not running.
param([int]$Seconds = 20, [double]$MaxMb = 50, [double]$MaxCpu = 0.3)

# Azr may run a small elevated helper with the same executable name. Measure
# the main UI process, which owns the queue and the live previews.
$p = Get-Process -Name azr -ErrorAction SilentlyContinue |
    Sort-Object PrivateMemorySize64 -Descending | Select-Object -First 1
if (-not $p) { Write-Host "azr.exe is not running"; exit 2 }

$cores = [Environment]::ProcessorCount
$cpu0 = $p.TotalProcessorTime.TotalSeconds
$t0 = Get-Date
$peak = 0.0
for ($i = 0; $i -lt $Seconds; $i++) {
    Start-Sleep -Seconds 1
    $p.Refresh()
    $mb = $p.PrivateMemorySize64 / 1MB
    if ($mb -gt $peak) { $peak = $mb }
}
$p.Refresh()
$wall = ((Get-Date) - $t0).TotalSeconds
$cpu = (($p.TotalProcessorTime.TotalSeconds - $cpu0) / $wall / $cores) * 100
$mb = $p.PrivateMemorySize64 / 1MB

Write-Host ("private: {0:N1} MB (peak {1:N1}), cpu: {2:N2} %, threads: {3}" -f $mb, $peak, $cpu, $p.Threads.Count)
if ($mb -gt $MaxMb -or $cpu -gt $MaxCpu) {
    Write-Host ("OVER BUDGET (limit {0} MB / {1} %)" -f $MaxMb, $MaxCpu)
    exit 1
}
Write-Host "OK"
