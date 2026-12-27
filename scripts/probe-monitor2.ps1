# Records, while the user plays, every change of the monitor layout and of
# the position of every visible top-level window (only changes are written).
# Usage: powershell -File scripts\probe-monitor2.ps1 [-Minutes 20] [-Out path]
param([int]$Minutes = 20, [string]$Out = "$env:TEMP\probe-monitor2.log")

Add-Type @'
using System; using System.Text; using System.Collections.Generic;
using System.Runtime.InteropServices; using System.Diagnostics;
public static class P {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  delegate bool MonEnum(IntPtr h, IntPtr dc, ref RECT r, IntPtr d);
  delegate bool WinEnum(IntPtr h, IntPtr d);
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonEnum f, IntPtr d);
  [DllImport("user32.dll")] static extern bool EnumWindows(WinEnum f, IntPtr d);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  static Dictionary<IntPtr, string> last = new Dictionary<IntPtr, string>();
  static string lastMon = "";
  public static void Init() { SetProcessDpiAwarenessContext(new IntPtr(-4)); }
  static string Name(IntPtr h) {
    var sb = new StringBuilder(128); GetWindowText(h, sb, 128); uint pid; GetWindowThreadProcessId(h, out pid);
    string p = "?"; try { p = Process.GetProcessById((int)pid).ProcessName; } catch {}
    return p + " '" + sb.ToString() + "'";
  }
  public static List<string> Tick() {
    var o = new List<string>();
    var mons = new List<string>();
    EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (IntPtr h, IntPtr dc, ref RECT r, IntPtr d) => {
      mons.Add(string.Format("({0},{1},{2},{3})", r.L, r.T, r.R, r.B)); return true; }, IntPtr.Zero);
    string m = string.Join(" ", mons);
    if (m != lastMon) { o.Add("MONITORS " + m + " fg=" + Name(GetForegroundWindow())); lastMon = m; }
    var seen = new HashSet<IntPtr>();
    EnumWindows((h, d) => {
      if (!IsWindowVisible(h) || IsIconic(h)) return true;
      RECT r; if (!GetWindowRect(h, out r) || r.R - r.L < 200) return true;
      seen.Add(h);
      string s = string.Format("({0},{1},{2},{3})", r.L, r.T, r.R, r.B);
      string old; last.TryGetValue(h, out old);
      if (old != s) { if (old != null) o.Add("MOVE " + h + " " + Name(h) + " " + old + " -> " + s); last[h] = s; }
      return true; }, IntPtr.Zero);
    return o;
  }
}
'@
[P]::Init()
"start $(Get-Date -Format o)" | Out-File $Out -Encoding utf8
foreach ($line in [P]::Tick()) { "$(Get-Date -Format 'HH:mm:ss.fff') $line" | Out-File $Out -Append -Encoding utf8 }
$end = (Get-Date).AddMinutes($Minutes)
while ((Get-Date) -lt $end) {
    foreach ($line in [P]::Tick()) { "$(Get-Date -Format 'HH:mm:ss.fff') $line" | Out-File $Out -Append -Encoding utf8 }
    Start-Sleep -Milliseconds 250
}
"end $(Get-Date -Format o)" | Out-File $Out -Append -Encoding utf8
