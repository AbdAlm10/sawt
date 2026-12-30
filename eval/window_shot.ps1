# Opens the real settings window and photographs it (PrintWindow, so other windows are never captured).
param([string]$Exe = "$PSScriptRoot\..\target\e2e\release\sawt.exe", [string]$Out)
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr](-4))
$t = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process $Exe -PassThru
$title = "SAWT $([char]0x635)$([char]0x648)$([char]0x62A)"
do { Start-Sleep -Milliseconds 30; $h = [W]::FindWindowW([NullString]::Value, $title) } until ($h -ne 0 -or $t.Elapsed.TotalSeconds -gt 20)
"window after $($t.ElapsedMilliseconds) ms"; Start-Sleep 4
$r = New-Object W+R; [void][W]::GetWindowRect($h, [ref]$r)
$b = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc()
[void][W]::PrintWindow($h, $dc, 2); $g.ReleaseHdc($dc); $b.Save($Out)
function Tree { $all = Get-CimInstance Win32_Process; $ids = @($p.Id); do { $n = $ids.Count; $ids = @($ids + ($all | Where-Object { $ids -contains $_.ParentProcessId }).ProcessId | Select-Object -Unique) } while ($ids.Count -gt $n); $l = $all | Where-Object { $ids -contains $_.ProcessId }; "{0} processes, {1:N0} MB" -f @($l).Count, (($l | Measure-Object PrivatePageCount -Sum).Sum / 1MB) }
"window open:   $(Tree)"
[void][W]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 4
"window closed: $(Tree), still running: $(-not $p.HasExited)"
Stop-Process $p -Force
