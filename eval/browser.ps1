# The same promise in a real browser: a form that submits on Enter must not notice anything but the text.
param([string]$Exe = "$PSScriptRoot\..\target\e2e\release\sawt.exe", [string]$Clip = 'syr_008.wav', [int]$Ms = 6400)
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class B {
  delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(P p, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte s, uint f, UIntPtr x);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool on);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  public static string Title(IntPtr h) { var s = new StringBuilder(2000); GetWindowTextW(h, s, 2000); return s.ToString(); }
  public static IntPtr Find() { IntPtr r = IntPtr.Zero; EnumWindows((h, l) => { if (Title(h).StartsWith("SAWTTEST")) { r = h; return false; } return true; }, IntPtr.Zero); return r; }
  public static void Focus(IntPtr h) { uint f = GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero), me = GetCurrentThreadId(); AttachThreadInput(me, f, true); SetForegroundWindow(h); AttachThreadInput(me, f, false); }
  public static void Key(byte vk, bool up) { keybd_event(vk, 0, up ? 2u : 0u, UIntPtr.Zero); }
  public static void Hit(byte vk) { Key(vk, false); System.Threading.Thread.Sleep(30); Key(vk, true); System.Threading.Thread.Sleep(30); }
}
'@
$data = Join-Path (Split-Path $Exe) 'data'; New-Item -ItemType Directory -Force $data | Out-Null
'{"onboarded":true,"hotkey":"Alt+F11","version":1,"hotkeyMode":"enter"}' | Set-Content "$data\settings.json" -Encoding ascii
$env:SAWT_AUDIO_FILE = "$PSScriptRoot\clips\$Clip"
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$prof = Join-Path $env:TEMP 'sawt-edge-test'
$p = Start-Process $Exe -ArgumentList '--hidden' -PassThru -WindowStyle Hidden
$e = Start-Process $edge -ArgumentList "--user-data-dir=`"$prof`"", '--no-first-run', '--window-size=900,360', "--app=file:///$($PSScriptRoot.Replace([char]92, [char]47))/browser_test.html" -PassThru
try {
  $t = [Diagnostics.Stopwatch]::StartNew(); do { Start-Sleep -Milliseconds 100; $h = [B]::Find() } until ($h -ne 0 -or $t.Elapsed.TotalSeconds -gt 20)
  Start-Sleep 2; [B]::Focus($h); Start-Sleep -Milliseconds 400
  if ([B]::GetForegroundWindow() -ne $h) { 'cannot take focus, stopping'; exit 4 }
  # Held far longer than a tap, Alt released last, then pressed again: neither may end the recording.
  [B]::Key(0x12, $false); [B]::Key(0x7A, $false); Start-Sleep -Milliseconds 700; [B]::Key(0x7A, $true); [B]::Key(0x12, $true)
  Start-Sleep -Milliseconds 300; [B]::Key(0x12, $false); [B]::Hit(0x7A); [B]::Key(0x12, $true)
  Start-Sleep 1; foreach ($v in 0x41, 0x20, 0x42, 0x08, 0x09) { [B]::Hit($v) }
  "while the widget is open: $([B]::Title($h))"
  Start-Sleep -Milliseconds ($Ms - 1300)
  $w = [Diagnostics.Stopwatch]::StartNew(); [B]::Hit(0x0D); [B]::Hit(0x0D)
  while ([B]::Title($h) -match 'text=$|TEST$' -and $w.ElapsedMilliseconds -lt 5000) { Start-Sleep -Milliseconds 5 }
  "text after $($w.ElapsedMilliseconds) ms"; Start-Sleep 1
  "after two quick Enters: $([B]::Title($h))"
  [B]::Hit(0x0D); Start-Sleep -Milliseconds 300
  "one more Enter, now for the page: $([B]::Title($h))"
} finally {
  Stop-Process $p -Force -ErrorAction SilentlyContinue
  Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -match 'sawt-edge-test' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  Start-Sleep 1; Remove-Item $prof -Recurse -Force -ErrorAction SilentlyContinue
}
