# How well the Dock keeps up with the mouse on THIS machine: glides along the
# icons, then rests on each one (name tag, preview), while a second thread asks
# the Dock's thread for an answer every 2 ms. A late answer = frames in which
# the Dock could not follow the mouse. Moves the real mouse for ~35 s.
# Exit 0 = measured, 2 = no Dock on screen.
param([int]$Rounds = 3)
Add-Type @'
using System; using System.Text; using System.Threading; using System.Diagnostics; using System.Collections.Generic; using System.Runtime.InteropServices;
[StructLayout(LayoutKind.Sequential)] public struct DR { public int L, T, R, B; }
public static class DockPing {
  delegate bool CB(IntPtr h, IntPtr l);
  [DllImport("user32")] static extern bool EnumWindows(CB c, IntPtr l);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] public static extern bool GetWindowRect(IntPtr h, out DR r);
  [DllImport("user32")] public static extern bool SetProcessDPIAware();
  [DllImport("user32")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint ms, out IntPtr r);
  [DllImport("winmm")] static extern uint timeBeginPeriod(uint ms);
  [DllImport("kernel32")] public static extern uint SetThreadExecutionState(uint f);
  public static IntPtr Find(string cls) { IntPtr f = IntPtr.Zero;
    EnumWindows((h, l) => { var s = new StringBuilder(64); GetClassNameW(h, s, 64); if (s.ToString() == cls) { f = h; return false; } return true; }, IntPtr.Zero); return f; }
  static volatile bool run; static Thread t; static List<double> ms;
  public static void Start(IntPtr h) { timeBeginPeriod(1); ms = new List<double>(); run = true;
    t = new Thread(() => { var w = new Stopwatch(); IntPtr r; while (run) { w.Restart(); SendMessageTimeoutW(h, 0, IntPtr.Zero, IntPtr.Zero, 0, 2000, out r); ms.Add(w.Elapsed.TotalMilliseconds); Thread.Sleep(2); } });
    t.Priority = ThreadPriority.AboveNormal; t.Start(); }
  public static double[] Stop() { run = false; t.Join(); ms.Sort(); return ms.ToArray(); }
  // Steps of 4 ms like a real mouse, eased at both ends.
  public static void Glide(int x0, int x1, int y, int took) { var w = Stopwatch.StartNew();
    while (w.ElapsedMilliseconds < took) { double k = (double)w.ElapsedMilliseconds / took; k = k * k * (3 - 2 * k);
      SetCursorPos((int)(x0 + (x1 - x0) * k), y); Thread.Sleep(4); } SetCursorPos(x1, y); }
}
'@
[void][DockPing]::SetProcessDPIAware(); [void][DockPing]::SetThreadExecutionState([uint32]2147483651)
$dock = [DockPing]::Find('AzrDock'); $r = New-Object DR
if ($dock -eq [IntPtr]::Zero -or -not [DockPing]::GetWindowRect($dock, [ref]$r)) { 'no Dock'; exit 2 }
$w = $r.R - $r.L; $mid = [int](($r.L + $r.R) / 2)
# The Dock rises from the bottom edge; its window is wider than its card.
[void][DockPing]::SetCursorPos($mid, $r.B - 2); [DockPing]::mouse_event(1, 0, 1, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 1200
$y = $r.T + [int](($r.B - $r.T) * 0.53); $a = $r.L + [int]($w * 0.08); $b = $r.R - [int]($w * 0.08)
function Report($what, $v) {
    $at = { param($q) $v[[math]::Min($v.Count - 1, [int]($v.Count * $q))] }
    '{0}: {1} asks, half within {2:n1} ms, 99 % within {3:n1}, worst {4:n0} ms; late over 6 ms {5}, over 16 ms {6}, over 24 ms {7}' -f $what, $v.Count, (& $at 0.5), (& $at 0.99), $v[-1], @($v | Where-Object { $_ -gt 6 }).Count, @($v | Where-Object { $_ -gt 16 }).Count, @($v | Where-Object { $_ -gt 24 }).Count
}
[DockPing]::Start($dock)
for ($i = 0; $i -lt $Rounds; $i++) { [DockPing]::Glide($a, $b, $y, 1500); [DockPing]::Glide($b, $a, $y, 1500) }
Report 'gliding' ([DockPing]::Stop())
[DockPing]::Start($dock)
$n = 16
for ($i = 0; $i -le $n; $i++) { $x = $a + [int](($b - $a) * $i / $n); [DockPing]::Glide([math]::Max($a, $x - [int](($b - $a) / $n)), $x, $y, 200); Start-Sleep -Milliseconds 650 }
Report 'resting' ([DockPing]::Stop())
[void][DockPing]::SetCursorPos($mid, [int]($r.T / 2)); [DockPing]::mouse_event(1, 1, 0, 0, [UIntPtr]::Zero)
exit 0
