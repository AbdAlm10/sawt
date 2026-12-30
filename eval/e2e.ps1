# End-to-end: real shortcut -> recorded Syrian speech -> engine -> text in another program's window.
# Needs a build with --features test-hooks. Refuses to run while somebody is using the machine.
param(
  [string]$Exe = "$PSScriptRoot\..\target\e2e\release\sawt.exe",
  [string[]]$Clips = @('syr_002.wav', 'cs_001.wav'),
  [ValidateSet('toggle', 'hold', 'restart', 'cancel', 'switch', 'crash', 'click', 'enter', 'escape', 'lock')][string]$Scenario = 'toggle',
  [string]$Shot, [string]$Set = '{}', [int]$IdleSeconds = 15, [byte]$SubmitVk = 0x0D, [byte]$CancelVk = 0x1B, [int]$Stop, [switch]$Keep
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class N {
  [StructLayout(LayoutKind.Sequential)] public struct LII { public uint cb; public uint t; }
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LII i);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte s, uint f, UIntPtr x);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool on);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  public static void Focus(IntPtr h) { uint f = GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero), me = GetCurrentThreadId(); AttachThreadInput(me, f, true); SetForegroundWindow(h); AttachThreadInput(me, f, false); }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  public static double Idle() { var i = new LII(); i.cb = 8; GetLastInputInfo(ref i); return (uint)(Environment.TickCount - (int)i.t) / 1000.0; }
}
'@
[void][N]::SetProcessDpiAwarenessContext([IntPtr](-4))
if ([N]::Idle() -lt $IdleSeconds) { "SKIPPED: somebody is using the computer (idle $([int][N]::Idle()) s)"; exit 3 }

function Pump([int]$ms) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.ElapsedMilliseconds -lt $ms) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 10 } }
function Key($vk, [bool]$up) { [N]::keybd_event($vk, 0, $(if ($up) { 2 } else { 0 }), [UIntPtr]::Zero) }
function Press { Key 0x11 $false; Key 0x12 $false; Key 0x7A $false }
function Release { Key 0x7A $true; Key 0x12 $true; Key 0x11 $true }
function Tap { Press; Pump 60; Release }
function Shoot($path) {
  $h = [N]::FindWindowW('SawtWidget', 'SAWT'); $r = New-Object N+R; [void][N]::GetWindowRect($h, [ref]$r)
  $b = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($r.L, $r.T, 0, 0, $b.Size); $b.Save($path); $g.Dispose(); $b.Dispose()
}

$data = Join-Path (Split-Path $Exe) 'data'
New-Item -ItemType Directory -Force $data | Out-Null
$settings = @{ onboarded = $true; hotkey = 'Ctrl+Alt+F11'; version = 1; hotkeyMode = 'smart' } ; ($Set | ConvertFrom-Json).PSObject.Properties | ForEach-Object { $settings[$_.Name] = $_.Value }
[IO.File]::WriteAllText("$data\settings.json", ($settings | ConvertTo-Json -Depth 5))
$log = "$PSScriptRoot\e2e.log"
$form = New-Object Windows.Forms.Form -Property @{ Text = 'SAWT test target'; Width = 900; Height = 420; TopMost = $true; StartPosition = 'CenterScreen' }
$box = New-Object Windows.Forms.TextBox -Property @{ Multiline = $true; Dock = 'Fill'; RightToLeft = 'Yes'; Font = (New-Object Drawing.Font 'Segoe UI', 14) }
$form.Controls.Add($box); $form.Show(); Pump 200
[Windows.Forms.Clipboard]::SetText('my clipboard')
$p = $null
try {
  foreach ($clip in $Clips) {
    if ($p) { Stop-Process $p -Force; $p.WaitForExit() }
    $wav = "$PSScriptRoot\clips\$clip"
    $env:SAWT_AUDIO_FILE = $wav; $env:SAWT_TRACE = '1'
    $p = Start-Process $Exe -ArgumentList '--hidden' -PassThru -RedirectStandardError $log -WindowStyle Hidden
    Pump 2500
    $box.Clear(); [N]::Focus($form.Handle); $box.Focus() | Out-Null; Pump 150
    if ([N]::GetForegroundWindow() -ne $form.Handle) { 'cannot take focus, stopping'; exit 4 }
    $ms = if ($Stop) { $Stop } else { [int]((Get-Item $wav).Length / 32) + 300 }
    switch ($Scenario) {
      'toggle'  { Tap; Pump ([int]($ms * 0.75)); if ($Shot) { Shoot $Shot }; Pump ([int]($ms * 0.25)); Tap }
      'hold'    { Press; Pump $ms; Release }
      # Stop and immediately start again: the second press must not be lost, texts must stay in order.
      'restart' { Tap; Pump $ms; Tap; Pump 60; Tap; Pump $ms; Tap }
      'cancel'  { Tap; Pump 1500; Key 0x1B $false; Key 0x1B $true; Pump 40; Tap; Pump $ms; Tap }
      # Enter, held long enough to auto-repeat: text lands once, and no line break leaks into the target.
      'enter'   { Tap; Pump $ms; if ($Shot) { Shoot $Shot }; foreach ($i in 1..12) { Key $SubmitVk $false; Pump 35 }; Key $SubmitVk $true }
      # Typing while the widget is open: nothing may reach the target. Then Enter twice, impatiently, and
      # right afterwards normal typing must work again.
      'lock'    { Tap; Pump 1200; foreach ($v in 0x41, 0x42, 0x20, 0x0D, 0x09, 0x08, 0x25) { if ($v -ne 0x0D) { Key $v $false; Pump 25; Key $v $true; Pump 25 } }; Key 0x11 $false; Key 0x41 $false; Key 0x41 $true; Key 0x11 $true
                  "while open: [$($box.Text)] focus kept: $($box.Focused)"; Pump ([math]::Max(0, $ms - 1600))
                  $h = [N]::FindWindowW('SawtWidget', 'SAWT'); $w = [Diagnostics.Stopwatch]::StartNew(); Key 0x0D $false
                  while ([N]::IsWindowVisible($h) -and $w.ElapsedMilliseconds -lt 3000) { [Windows.Forms.Application]::DoEvents() }; $gone = $w.ElapsedMilliseconds
                  while (-not $box.Text -and $w.ElapsedMilliseconds -lt 5000) { [Windows.Forms.Application]::DoEvents() }; $typed = $w.ElapsedMilliseconds
                  Key 0x0D $true; Pump 60; Key 0x0D $false; Key 0x0D $true; Pump 600; $a = $box.Text; Key 0x58 $false; Key 0x58 $true; Pump 150
                  "widget gone after $gone ms, text in the box after $typed ms, line breaks leaked: $($a.Contains("`n")), typing works again: $($box.Text.Length -eq $a.Length + 1)" }
      # Escape: nothing may be written; afterwards Enter must belong to the application again.
      'escape'  { Tap; Pump $ms; Key $CancelVk $false; Key $CancelVk $true; Pump 1500; "after Esc: [$($box.Text)]"; Key 0x0D $false; Key 0x0D $true; Pump 200; "Enter reaches the app again: $($box.Text -eq "`r`n")"; continue }
      # A real mouse click on the widget's stop button; focus must stay in the target.
      'click'   { Tap; Pump $ms; $c = [Windows.Forms.Cursor]::Position; $h = [N]::FindWindowW('SawtWidget', 'SAWT'); $r = New-Object N+R; [void][N]::GetWindowRect($h, [ref]$r); $k = ($r.Rt - $r.L) / 460
                  [void][N]::SetCursorPos([int]($r.L + 86 * $k), [int]($r.T + 177 * $k)); Pump 60; [N]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Pump 40; [N]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); [void][N]::SetCursorPos($c.X, $c.Y)
                  Pump 900; "focus kept: $([N]::GetForegroundWindow() -eq $form.Handle), box focused: $($box.Focused)" }
      'crash'   { Tap; Pump ([int]($ms * 0.6)); Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id) AND Name='llama-server.exe'" | ForEach-Object { 'killing engine'; Stop-Process -Id $_.ProcessId -Force }; Pump ([int]($ms * 0.4)); Tap }
      'switch'  { Tap; Pump $ms; $other = New-Object Windows.Forms.Form -Property @{ Text = 'other'; TopMost = $true }; $other.Show(); [N]::Focus($other.Handle); Pump 100; Tap }
    }
    $t = [Diagnostics.Stopwatch]::StartNew(); $want = if ($Scenario -eq 'restart') { 2 } else { 1 }
    while (@(Select-String -Path $log -Pattern 'inserted error' -ErrorAction SilentlyContinue).Count -lt $want -and $t.Elapsed.TotalSeconds -lt 60) { Pump 50 }
    Pump 700
    "--- $clip ($Scenario)"
    Get-Content $log -Encoding UTF8
    "form is $($form.Handle), last real input $([math]::Round([N]::Idle(), 1)) s ago"
    "BOX: $($box.Text.Replace("`r`n", "<NEWLINE>"))"
    "CLIPBOARD: $([Windows.Forms.Clipboard]::GetText())"
  }
} finally {
  Release
  if ($p -and -not $Keep) { Stop-Process $p -Force -ErrorAction SilentlyContinue }
  $form.Close()
}
