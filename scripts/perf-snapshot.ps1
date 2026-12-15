# Đo nhanh một bản Azr đang chạy, không đụng chuột: RAM/CPU 15 s (measure-ram.ps1)
# và tổng hợp stall/span của phiên Azr hiện tại, rồi thêm một dòng vào docs/hieu-nang-theo-ban.md.
param([Parameter(Mandatory)][string]$Label, [int]$MaxMb = 80)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ram = & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'measure-ram.ps1') -MaxMb $MaxMb 2>&1 | Out-String
$m = [regex]::Match($ram, 'private: ([\d.,]+) MB \(peak ([\d.,]+)\), cpu: ([\d.,]+) %')
$log = Join-Path $env:APPDATA 'Azr\Azr.log'
$azr = Get-Process azr -ErrorAction SilentlyContinue | Sort-Object StartTime | Select-Object -First 1
$lines = if ($azr) { Get-Content $log | Where-Object { $_ -match "pid=$($azr.Id) " } } else { @() }
$stalls = @($lines | ForEach-Object { if ($_ -match 'stall: ms=(\d+)') { [int]$Matches[1] } })
$spans = @{}
foreach ($l in $lines) { if ($l -match 'span: ([\w.]+) ms=(\d+)') { $k = $Matches[1]; $v = [int]$Matches[2]; if (-not $spans[$k] -or $spans[$k] -lt $v) { $spans[$k] = $v } } }
$top = ($spans.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 3 | ForEach-Object { "$($_.Key) $($_.Value)" }) -join ', '
$mins = if ($azr) { [int]((Get-Date) - $azr.StartTime).TotalMinutes } else { 0 }
$maxStall = if ($stalls.Count) { ($stalls | Measure-Object -Maximum).Maximum } else { 0 }
$row = '| {0} | {1} | {2} MB (đỉnh {3}) | {4} % | {5} lần, lâu nhất {6} ms | {7} | {8} phút |' -f (Get-Date -Format 'yyyy-MM-dd HH:mm'), $Label, $m.Groups[1].Value, $m.Groups[2].Value, $m.Groups[3].Value, $stalls.Count, $maxStall, $top, $mins
Add-Content -Path (Join-Path $root 'docs\hieu-nang-theo-ban.md') -Value $row -Encoding utf8
$row
