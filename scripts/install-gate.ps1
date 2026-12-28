# The ONLY way a new build gets onto the user's machine (a hook blocks every other copy
# into D:\DATA\Azr). Steps:
#   1. refuse while a game runs (the restart would kill Azr mid-match)
#   2. back up the installed copy, install the zip, start Azr
#   3. wait for it to settle, then measure like a user: scripts/measure-smooth.ps1 -Populate
#      (minimize-to-queue fly, queue hover, island open/close) and scripts/measure-ram.ps1
#   4. any stall or RAM/CPU over budget -> put the previous copy back (unless -KeepOnFail)
# Writes the verdict to %TEMP%\azr-gate.txt. Exit 0 = installed and passed.
param(
    [Parameter(Mandatory)][string]$Zip,
    [string]$Target = 'D:\DATA\Azr-HA',   # where the user installed Azr-HA (12/2026)
    [double]$MaxMb = 50,
    [switch]$KeepOnFail,
    # Sếp said "không cần test" (11/12/2026): install now, measure nothing,
    # do not refuse because a game or fullscreen window is open.
    [switch]$SkipChecks
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$verdict = Join-Path $env:TEMP 'azr-gate.txt'
$installTo = $Target
. (Join-Path $here 'app-version.ps1')   # Update-AppVersion
$Target = $installTo   # the line above has its own -Target

$games = Get-Process -ErrorAction SilentlyContinue |
    Where-Object {
        $_.Path -match '\\(Riot Games\\League of Legends\\Game|steamapps\\common|Epic Games\\|VALORANT\\live)' -or
        $_.ProcessName -match '^(League of Legends|VALORANT-Win64-Shipping|FortniteClient-Win64-Shipping)$'
    }
if ($games -and -not $SkipChecks) { Write-Host ('game running: ' + ($games.Name -join ', ') + ' -> not installing'); exit 3 }
# On a locked screen clicks reach nobody: the test would fail, or pass, for nothing.
if (-not $SkipChecks -and (Get-Process LogonUI -ErrorAction SilentlyContinue)) { Write-Host 'the screen is locked -> not installing now'; exit 3 }
# The test moves the mouse and needs the queue and island on screen: never while the
# user watches something fullscreen (it would disturb them and measure nothing).
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Fg {
  [StructLayout(LayoutKind.Sequential)] public struct RC { public int L, T, R, B; }
  [DllImport("user32")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32")] static extern bool GetWindowRect(IntPtr h, out RC r);
  [DllImport("user32")] static extern int GetSystemMetrics(int i);
  [DllImport("user32")] static extern bool SetProcessDPIAware();
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, System.Text.StringBuilder s, int n);
  public delegate bool CB(IntPtr h, IntPtr l);
  [DllImport("user32")] static extern bool EnumWindows(CB c, IntPtr l);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32")] static extern int GetWindowLongW(IntPtr h, int i);
  [DllImport("dwmapi")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int n);
  // Any visible window covering the whole screen (not only the one in front):
  // a fullscreen video behind comes forward when the test minimizes its app.
  public static bool Fullscreen() { SetProcessDPIAware(); bool hit = false;
    EnumWindows((h, l) => { if (!IsWindowVisible(h) || IsIconic(h)) return true;
      var c = new System.Text.StringBuilder(64); GetClassNameW(h, c, 64); var k = c.ToString();
      if (k == "Progman" || k == "WorkerW" || k.StartsWith("Azr")) return true;   // desktop, Azr itself
      // Click-through or tool windows (NVIDIA overlay, Windows input host) cover
      // the screen invisibly; they are not something the user is watching.
      int ex = GetWindowLongW(h, -20);
      if ((ex & 0x20) != 0 || (ex & 0x80) != 0 || k == "Windows.UI.Core.CoreWindow") return true;
      // Store apps leave empty full-size frames that Windows keeps hidden (cloaked).
      int cloaked; if (DwmGetWindowAttribute(h, 14, out cloaked, 4) == 0 && cloaked != 0) return true;
      RC r; if (!GetWindowRect(h, out r)) return true;
      if (r.L <= 0 && r.T <= 0 && r.R >= GetSystemMetrics(0) && r.B >= GetSystemMetrics(1)) { hit = true; return false; }
      return true; }, IntPtr.Zero);
    return hit; }
}
'@
if (-not $SkipChecks -and [Fg]::Fullscreen()) { Write-Host 'a fullscreen window is in front (video/game) -> not installing now'; exit 3 }

# The admin helper (a second azr.exe running as administrator) cannot be
# killed from here; it quits by itself ~2 s after Azr is gone.
function Stop-Azr {
    foreach ($p in Get-Process azr, azr-guard -ErrorAction SilentlyContinue) {
        try { Stop-Process -Id $p.Id -Force -ErrorAction Stop } catch {}
    }
    for ($i = 0; $i -lt 40 -and (Get-Process azr -ErrorAction SilentlyContinue); $i++) {
        Start-Sleep -Milliseconds 250
    }
}
# Copies a build over the install. azr_minimize_hook.dll is loaded by other
# programs (Chrome, Claude...) and cannot be overwritten while they run: a file
# with the same content is skipped, a changed locked one is renamed aside first.
function Copy-Build([string]$From, [string]$To) {
    $root = (Resolve-Path $From).Path.TrimEnd('\')
    foreach ($f in Get-ChildItem $From -Recurse -File) {
        $dst = Join-Path $To $f.FullName.Substring($root.Length).TrimStart('\')
        New-Item -ItemType Directory -Force (Split-Path $dst) | Out-Null
        if ((Test-Path $dst) -and ((Get-FileHash $dst).Hash -eq (Get-FileHash $f.FullName).Hash)) { continue }
        try { Copy-Item $f.FullName $dst -Force -ErrorAction Stop }
        catch {
            # An earlier .old may still be in use too: never the same name twice.
            Move-Item $dst "$dst.$([guid]::NewGuid().ToString('N').Substring(0,8)).old" -Force
            Copy-Item $f.FullName $dst -Force
        }
    }
}
# Leftovers no program holds any more.
Get-ChildItem $Target -Filter *.old -File -Recurse -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
$backup = "$Target.prev"
if (Test-Path $backup) { Remove-Item $backup -Recurse -Force }
Stop-Azr
Start-Sleep -Seconds 1
if (Test-Path $Target) { Copy-Item $Target $backup -Recurse }

$tmp = Join-Path $env:TEMP 'azr-gate-unpack'
if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force }
Expand-Archive -Force $Zip $tmp
$exe = Get-ChildItem $tmp -Recurse -Filter azr.exe | Select-Object -First 1
Copy-Build $exe.DirectoryName $Target
Remove-Item $tmp -Recurse -Force
Update-AppVersion $Target
Start-Process explorer.exe "$Target\azr.exe"
if ($SkipChecks) { Write-Host 'GATE: SKIPPED (installed without measuring, user said skip)'; exit 0 }
Start-Sleep -Seconds 30

$smooth = & powershell -NoProfile -ExecutionPolicy Bypass -File "$here\measure-smooth.ps1" -Populate
$smoothOk = $LASTEXITCODE -eq 0
Start-Sleep -Seconds 20
# Live queue previews (a setting, off by default) load the GPU driver: the user
# allowed 80 MB while they are on; the default stays 50 MB.
$cfg = Join-Path $env:APPDATA 'Azr\settings.cfg'
if ((Test-Path $cfg) -and (Select-String -Path $cfg -Pattern '^(stage_live=true|stage_preview_mode=hover)$' -Quiet)) {
    $MaxMb = [math]::Max($MaxMb, 80)
}
$ram = & powershell -NoProfile -ExecutionPolicy Bypass -File "$here\measure-ram.ps1" -MaxMb $MaxMb
$ramOk = $LASTEXITCODE -eq 0

$report = @("zip: $Zip", ($smooth -join "`n"), ($ram -join "`n"))
$pass = $smoothOk -and $ramOk
$report += if ($pass) { 'GATE: PASS' } else { 'GATE: FAIL' }
$report -join "`n" | Set-Content $verdict -Encoding utf8
$report | ForEach-Object { Write-Host $_ }

if (-not $pass -and -not $KeepOnFail -and (Test-Path $backup)) {
    Stop-Azr
    Start-Sleep -Seconds 1
    Copy-Build $backup $Target
    Update-AppVersion $Target
    Start-Process explorer.exe "$Target\azr.exe"
    Write-Host 'rolled back to the previous build'
}
if ($pass) { exit 0 } else { exit 1 }
