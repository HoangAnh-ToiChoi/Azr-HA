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
  // Use Azr's edge window as the screen coordinate source. System metrics can
  // be DPI-virtualized in the elevated test process and miss the real edge.
  public static void PeekQueue() {
    var edge = Visible("AzrEdgeStrip"); RC r;
    if (edge != IntPtr.Zero && GetWindowRect(edge, out r)) {
      SetCursorPos(r.L + (r.R - r.L) / 2, r.T + (r.B - r.T) / 2); return;
    }
    SetCursorPos(GetSystemMetrics(0) - 1, GetSystemMetrics(1) / 2);
  }
  public delegate bool CB(IntPtr h, IntPtr l);
  [DllImport("user32")] public static extern bool SetProcessDPIAware();
  [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] static extern bool EnumWindows(CB c, IntPtr l);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32")] public static extern bool GetWindowRect(IntPtr h, out RC r);
  [DllImport("user32")] public static extern uint GetDpiForWindow(IntPtr h);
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
  public static IntPtr WindowForProcess(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { int owner; GetWindowThreadProcessId(h, out owner);
      if (owner == pid && IsWindowVisible(h)) { found = h; return false; } return true; }, IntPtr.Zero);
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
function OnScreen($h) {
    $r = New-Object RC; [S]::GetWindowRect($h, [ref]$r) | Out-Null
    $edge = [S]::Visible('AzrEdgeStrip')
    if ($edge -ne [IntPtr]::Zero) {
        $e = New-Object RC; [S]::GetWindowRect($edge,[ref]$e) | Out-Null
        $sw = $e.R; $sh = $e.B
    } else { $sw = [S]::GetSystemMetrics(0); $sh = [S]::GetSystemMetrics(1) }
    # A queued window keeps a few pixels inside the corner: that is not on screen.
    return ($r.R -gt 100 -and $r.B -gt 100 -and $r.L -lt $sw - 100 -and $r.T -lt $sh - 100)
}
# A laptop left alone for the test dozes off in the middle of it: clicks then
# reach nobody. Awake, screen on, until this script ends; the nudge wakes it.
Add-Type -Namespace Azr -Name Awake -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags); [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, System.UIntPtr e);'
[void][Azr.Awake]::SetThreadExecutionState([uint32]2147483651)   # continuous, system, display
[Azr.Awake]::mouse_event(1, 1, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 500

$done = @()
$lost = @()

$opened = @()
if ($Populate) {
    foreach ($app in 'charmap.exe', 'msinfo32.exe') { $opened += Start-Process $app -PassThru; Start-Sleep -Milliseconds 2000 }
    # Target a window created by this measurement. The foreground can still be
    # Azr or another app when msinfo32 starts slowly, which made the old test
    # minimize one HWND and then try to restore a different one.
    $win = [IntPtr]::Zero
    for ($attempt = 0; $attempt -lt 20 -and $win -eq [IntPtr]::Zero; $attempt++) {
        $win = [S]::WindowForProcess($opened[-1].Id)
        if ($win -eq [IntPtr]::Zero) { $win = [S]::WindowForProcess($opened[0].Id) }
        if ($win -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 250 }
    }
    if ($win -eq [IntPtr]::Zero) { $lost += 'quick re-minimize: test window did not open'; $done += 'minimize to queue' }
    else {
    [S]::ShowWindow($win, 6) | Out-Null   # minimize: flies to the queue
    Start-Sleep -Milliseconds 1500
    $done += 'minimize to queue'
    # The user's quick sequence: minimize, click its queue card at once, minimize again.
    [S]::PeekQueue(); Start-Sleep -Milliseconds 700
    $q = [S]::Visible('AzrStageStrip')
    if ($q -ne [IntPtr]::Zero) {
        $r = New-Object RC; [S]::GetWindowRect($q, [ref]$r) | Out-Null
        $edge = [S]::Visible('AzrEdgeStrip')
        if ($edge -ne [IntPtr]::Zero) {
            $e = New-Object RC; [S]::GetWindowRect($edge,[ref]$e) | Out-Null
            $sw = $e.R; $sh = $e.B
        } else { $sw = [S]::GetSystemMetrics(0); $sh = [S]::GetSystemMetrics(1) }
        # AzrStageStrip can temporarily report a screen-sized hit-test window.
        # In that case its HWND center is the middle of the desktop (often Dock),
        # not the visible card at the right edge.
        if (($r.R - $r.L) -gt $sw * 0.8 -or ($r.B - $r.T) -gt $sh * 0.8) {
            $cfg = Join-Path $env:APPDATA 'Azr\settings.cfg'
            $size = 111
            if (Test-Path $cfg) {
                $m = Select-String -Path $cfg -Pattern '^stage_size=(\d+)$' | Select-Object -First 1
                if ($m) { $size = [int]$m.Matches[0].Groups[1].Value }
            }
            $dpi = [math]::Max(96, [S]::GetDpiForWindow($q)) / 96.0
            $cx = [int]($sw - (26 + $size / 2) * $dpi)
            $ys = @(($sh / 2 - 260), ($sh / 2 - 190), ($sh / 2 - 120), ($sh / 2 - 50), ($sh / 2 + 20), ($sh / 2 + 90), ($sh / 2 + 160), ($sh / 2 + 230))
        } else {
            $cx = [int](($r.L + $r.R) / 2)
            $ys = @(); for ($y = $r.T + 30; $y -lt $r.B; $y += 70) { $ys += $y }
        }
        foreach ($y in $ys) {
            # The target can be restored without becoming foreground yet; its
            # non-iconic state is the reliable signal that its queue card worked.
            if (-not [S]::IsIconic($win) -and (OnScreen $win)) { break }
            [S]::Click($cx, $y); Start-Sleep -Milliseconds 350
        }
        Start-Sleep -Milliseconds 400
        if (-not [S]::IsIconic($win) -and (OnScreen $win)) {
            Start-Sleep -Milliseconds 500
            [S]::ShowWindow($win, 6) | Out-Null
            Start-Sleep -Milliseconds 1500
            if ([S]::IsWindow($win) -and (OnScreen $win)) { $lost += 'quick re-minimize: window stayed on screen' }
            if ([S]::IsWindow($win) -and [S]::IsIconic($win)) { $lost += 'quick re-minimize: window left minimized (lost, not in the queue)' }
        } else { $lost += 'quick re-minimize: queue click did not restore the test window' }
        $done += 'quick re-minimize'
    }
    }
}

[S]::PeekQueue(); Start-Sleep -Milliseconds 700
$strip = [S]::Visible('AzrStageStrip')
if ($strip -ne [IntPtr]::Zero) {
    $r = New-Object RC; [S]::GetWindowRect($strip, [ref]$r) | Out-Null
    $edge = [S]::Visible('AzrEdgeStrip')
    if ($edge -ne [IntPtr]::Zero) {
        $e = New-Object RC; [S]::GetWindowRect($edge,[ref]$e) | Out-Null
        $sw = $e.R; $sh = $e.B
    } else { $sw = [S]::GetSystemMetrics(0); $sh = [S]::GetSystemMetrics(1) }
    if (($r.R - $r.L) -gt $sw * 0.8 -or ($r.B - $r.T) -gt $sh * 0.8) {
        $cfg = Join-Path $env:APPDATA 'Azr\settings.cfg'
        $size = 111
        if (Test-Path $cfg) {
            $m = Select-String -Path $cfg -Pattern '^stage_size=(\d+)$' | Select-Object -First 1
            if ($m) { $size = [int]$m.Matches[0].Groups[1].Value }
        }
        $dpi = [math]::Max(96, [S]::GetDpiForWindow($strip)) / 96.0
        $cx = [int]($sw - (26 + $size / 2) * $dpi)
        $top = [int]($sh / 2 - 250); $bottom = [int]($sh / 2 + 250)
    } else {
        $cx = [int](($r.L + $r.R) / 2)
        $top = $r.T + 20; $bottom = $r.B - 20
    }
    for ($n = 0; $n -lt 3; $n++) {
        Glide $cx $top $cx $bottom 1200
        Glide $cx $bottom $cx $top 1200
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
