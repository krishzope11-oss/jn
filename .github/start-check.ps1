# Starts Glide like a user would and fails unless its window really appears.
param([string]$Exe)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$bad = 0
Add-Type @"
using System; using System.Runtime.InteropServices;
public class In {
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, IntPtr e);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern int GetWindowRgnBox(IntPtr h, out RECT r);
  public struct RECT { public int L, T, R, B; }
  public static int Height(IntPtr h) { RECT r; return GetWindowRgnBox(h, out r) == 0 ? -1 : r.B - r.T; }
}
"@
function Shot($name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  [System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $i.Size)
  $m = New-Object System.IO.MemoryStream
  $i.Save($m, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  $t = [Convert]::ToBase64String($m.ToArray())
  "SHOT-BEGIN $name"
  for ($k = 0; $k -lt $t.Length; $k += 4000) { "SHOT " + $t.Substring($k, [Math]::Min(4000, $t.Length - $k)) }
  "SHOT-END"
  $c = @{}; for ($x = 0; $x -lt $b.Width; $x += 9) { for ($y = 0; $y -lt $b.Height; $y += 9) { $c[$i.GetPixel($x, $y).ToArgb()] = 1 } }
  "colours on screen: $($c.Count)"
}
foreach ($a in @("", "--page settings", "--renderer directx", "--bar --preview", "--bar --opened", "--bar --opened --renderer directx")) {
  "=== start [$a]"
  Remove-Item "$env:APPDATA\Glide" -Recurse -Force -ErrorAction SilentlyContinue
  if ($a) { Start-Process $Exe -ArgumentList $a } else { Start-Process $Exe }
  Start-Sleep 8
  $w = Get-Process | Where-Object { $_.Name -like "glide*" -and $_.MainWindowTitle -like "Glide*" }
  if (-not $w -and $a -like "--bar*" -and [In]::FindWindow([NullString]::Value, "Glide bar") -ne [IntPtr]::Zero) { $w = @(Get-Process | Where-Object { $_.Name -like "glide*" }) }
  if ($w) { "OK window, memory $([int]($w[0].WorkingSet64/1MB)) MB, responding $($w[0].Responding)" } else { "FAIL no window"; $bad++ }
  Shot ($a -replace "[^a-z]", "")
  if (Test-Path "$env:APPDATA\Glide\error.log") { Get-Content "$env:APPDATA\Glide\error.log" }
  Get-Process | Where-Object { $_.Name -like "glide*" } | Stop-Process -Force
  Start-Sleep 1
}

"=== using the bar"
$dir = "$env:APPDATA\Glide"
Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
New-Item $dir -ItemType Directory | Out-Null
Set-Content "$dir\config.json" '{"bar": true}'
Start-Process $Exe -ArgumentList "--bar"
Start-Sleep 7
function Handle { [In]::FindWindow([NullString]::Value, "Glide bar") }
function Bar { $h = Handle; if ($h -ne [IntPtr]::Zero) { $p = 0; [In]::GetWindowThreadProcessId($h, [ref]$p) | Out-Null; Get-Process -Id $p } }
function Expect($what, $ok) { if ($ok) { "OK $what" } else { "FAIL $what"; $script:bad++ } }
function Tall { [In]::Height((Handle)) }
function Summon { [In]::keybd_event(0x12,0,0,0); [In]::keybd_event(0x20,0,0,0); [In]::keybd_event(0x20,0,2,0); [In]::keybd_event(0x12,0,2,0); Start-Sleep 2 }
$idle = Tall; "idle height $idle"
Expect "starts small" ($idle -gt 10 -and $idle -lt 80)
$c0 = (Bar).TotalProcessorTime.TotalSeconds; Start-Sleep 5
"idle CPU $([math]::Round(((Bar).TotalProcessorTime.TotalSeconds - $c0) / 5 * 100, 1))% of one core"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Buttons {
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $c = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ClassNameProperty, "Shell_TrayWnd")
  $bar = $root.FindFirst("Children", $c)
  $bar.FindAll("Descendants", [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }
}
function OffTaskbar($when) {
  $x = [In]::GetWindowLong((Handle), -20)
  $b = Buttons
  Expect "no taskbar button $when" ((($x -band 0x80) -ne 0) -and (($x -band 0x40000) -eq 0) -and -not ($b -match "Glide"))
}
"taskbar has: $((Buttons) -join ' | ')"
OffTaskbar "at rest"
$h = (Handle)
[In]::ShowWindow($h, 0) | Out-Null; Start-Sleep 1; [In]::ShowWindow($h, 4) | Out-Null; Start-Sleep 2
OffTaskbar "after a full-screen app"
Summon; Expect "Alt+Space opens it" ((Tall) -gt 150)
[System.Windows.Forms.SendKeys]::SendWait("edge"); Start-Sleep 2
Shot "typed"
[System.Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 2
Expect "Esc closes it" ((Tall) -eq $idle)
$w = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width
[In]::SetCursorPos([int]($w / 2), 26) | Out-Null; Start-Sleep 1
[In]::mouse_event(2,0,0,0,0); Start-Sleep -Milliseconds 80; [In]::mouse_event(4,0,0,0,0); Start-Sleep 2
Expect "a click opens it" ((Tall) -gt 150)
[In]::SetCursorPos([int]($w / 2), 500) | Out-Null; Start-Sleep 1
[In]::mouse_event(2,0,0,0,0); Start-Sleep -Milliseconds 80; [In]::mouse_event(4,0,0,0,0); Start-Sleep 2
Expect "a click elsewhere closes it" ((Tall) -eq $idle)
Set-Content "$dir\config.json" '{"bar": false}'; Start-Sleep 4
Expect "switching it off ends it" (-not (Bar))
Get-Content "$dir\error.log" -ErrorAction SilentlyContinue
Get-Process | Where-Object { $_.Name -like "glide*" } | Stop-Process -Force
exit $bad
