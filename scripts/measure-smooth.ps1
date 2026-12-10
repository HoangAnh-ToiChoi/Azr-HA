# Measures how smooth Azr is on THIS machine by doing what a user does:
# (with -Populate) opens two classic apps so the right-hand queue has cards and
# minimizes one (fly to the queue), then glides the mouse over the queue and
# the Dynamic Island. Azr logs every UI-thread message that took > 24 ms
# ("stall") and the slow steps inside it ("span"); this script collects them.
# A stall = a frozen frame the user sees (hover that sticks, a jerky fly).
# Exit 0 = SMOOTH (no stall), 1 = JANKY, 2 = Azr not running.
# It moves the real mouse for ~25 s: do not touch the mouse while it runs.
param([switch]$Populate)

Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
[StructLayout(LayoutKind.Sequential)] public struct RC { public int L, T, R, B; }
public static class S {
  [DllImport("user32")] public static extern int GetSystemMetrics(int i);
  // The queue hides while a window covers the right edge; touching the edge peeks it.
  public static void PeekQueue() { SetCursorPos(GetSystemMetrics(0) - 1, GetSystemMetrics(1) / 2); }
  public delegate bool CB(IntPtr h, IntPtr l);
  [DllImport("user32")] public static extern bool SetProcessDPIAware();
  [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] static extern bool EnumWindows(CB c, IntPtr l);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32")] public static extern bool GetWindowRect(IntPtr h, out RC r);
  [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32")] public static extern bool IsWindow(IntPtr h);
  [DllImport("user32")] public static extern void mouse_event(int f, int x, int y, int d, int e);
  public static void Click(int x, int y) { SetCursorPos(x, y); mouse_event(2, 0, 0, 0, 0); mouse_event(4, 0, 0, 0, 0); }
  public static IntPtr Visible(string cls) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { var s = new StringBuilder(64); GetClassNameW(h, s, 64);
      if (s.ToString() == cls && IsWindowVisible(h)) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
}
'@
[S]::SetProcessDPIAware() | Out-Null
if (-not (Get-Process azr -ErrorAction SilentlyContinue)) { Write-Host 'azr.exe is not running'; exit 2 }
$log = Join-Path $env:APPDATA 'Azr\Azr.log'
$logStart = (Get-Item $log).Length

function Glide($x0, $y0, $x1, $y1, $ms) {
    $steps = [math]::Max(1, [int]($ms / 8))
    for ($i = 0; $i -le $steps; $i++) {
        $k = $i / $steps
        [S]::SetCursorPos([int]($x0 + ($x1 - $x0) * $k), [int]($y0 + ($y1 - $y0) * $k)) | Out-Null
        Start-Sleep -Milliseconds 8
    }
}
$done = @()
$lost = @()

$opened = @()
if ($Populate) {
    foreach ($app in 'charmap.exe', 'msinfo32.exe') { $opened += Start-Process $app -PassThru; Start-Sleep -Milliseconds 2000 }
    $win = [S]::GetForegroundWindow()
    [S]::ShowWindow($win, 6) | Out-Null   # minimize: flies to the queue
    Start-Sleep -Milliseconds 1500
    $done += 'minimize to queue'
    # The user's quick sequence: minimize, click its queue card at once, minimize again.
    [S]::PeekQueue(); Start-Sleep -Milliseconds 700
    $q = [S]::Visible('AzrStageStrip')
    if ($q -ne [IntPtr]::Zero) {
        $r = New-Object RC; [S]::GetWindowRect($q, [ref]$r) | Out-Null
        $cx = [int](($r.L + $r.R) / 2)
        for ($y = $r.T + 60; $y -lt $r.B -and [S]::GetForegroundWindow() -ne $win; $y += 70) {
            [S]::Click($cx, $y); Start-Sleep -Milliseconds 350
        }
        Start-Sleep -Milliseconds 400
        [S]::ShowWindow($win, 6) | Out-Null
        Start-Sleep -Milliseconds 1500
        if ([S]::IsWindow($win) -and [S]::IsIconic($win)) { $lost += 'quick re-minimize: window left minimized (lost, not in the queue)' }
        $done += 'quick re-minimize'
    }
}

[S]::PeekQueue(); Start-Sleep -Milliseconds 700
$strip = [S]::Visible('AzrStageStrip')
if ($strip -ne [IntPtr]::Zero) {
    $r = New-Object RC; [S]::GetWindowRect($strip, [ref]$r) | Out-Null
    $cx = [int](($r.L + $r.R) / 2)
    for ($n = 0; $n -lt 3; $n++) {
        Glide $cx ($r.T + 20) $cx ($r.B - 20) 1200
        Glide $cx ($r.B - 20) $cx ($r.T + 20) 1200
    }
    $done += 'queue hover'
} else { Write-Host 'queue: not on screen, skipped' }

$island = [S]::Visible('AzrNotch')
if ($island -ne [IntPtr]::Zero) {
    $r = New-Object RC; [S]::GetWindowRect($island, [ref]$r) | Out-Null
    $cx = [int](($r.L + $r.R) / 2)
    for ($n = 0; $n -lt 3; $n++) {
        Glide $cx 500 $cx ($r.T + 8) 250; Start-Sleep -Milliseconds 900
        Glide $cx ($r.T + 8) $cx 500 250; Start-Sleep -Milliseconds 900
    }
    $done += 'island open/close'
} else { Write-Host 'island: not on screen, skipped' }

$opened | ForEach-Object { try { Stop-Process -Id $_.Id -Force -ErrorAction Stop } catch {} }
Start-Sleep -Milliseconds 500
$fs = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite'); $fs.Seek($logStart, 'Begin') | Out-Null
$lines = (New-Object IO.StreamReader($fs)).ReadToEnd() -split "`n"
$fs.Close()
$stalls = @($lines | Where-Object { $_ -match ' stall: ' })
$spans = @($lines | Where-Object { $_ -match ' span: ' })

Write-Host ('checked: ' + ($done -join ', '))
Write-Host ("stalls (> 24 ms frozen): {0}" -f $stalls.Count)
$stalls | Select-Object -First 10 | ForEach-Object { Write-Host "  $_" }
$spans | Select-Object -First 20 | ForEach-Object { Write-Host "  $_" }
$lost | ForEach-Object { Write-Host "LOST: $_" }
if ($lost.Count -gt 0) { Write-Host 'BROKEN'; exit 1 }
# A case that could not run proves nothing: with -Populate all four must run.
if ($Populate -and $done.Count -lt 4) { Write-Host ('INCOMPLETE: only ' + ($done -join ', ')); exit 1 }
if ($stalls.Count -gt 0) { Write-Host 'JANKY'; exit 1 }
Write-Host 'SMOOTH'
