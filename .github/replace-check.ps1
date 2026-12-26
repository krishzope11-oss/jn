# Turns on "Make Glide the file explorer" and opens folders the way people and
# other programs do. Changes this account's settings, so only for a test machine.
param([string]$Exe)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$bad = 0
Add-Type @"
using System; using System.Collections.Generic; using System.Text; using System.Runtime.InteropServices;
public class W {
  delegate bool Cb(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(Cb c, IntPtr p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr ILCreateFromPath(string p);
  [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr f, uint n, IntPtr a, uint fl);
  // What browsers and most apps call for "Show in folder".
  public static int Reveal(string p) { return SHOpenFolderAndSelectItems(ILCreateFromPath(p), 0, IntPtr.Zero, 0); }
  public static string Text(IntPtr h) { var s = new StringBuilder(300); GetWindowText(h, s, 300); return s.ToString(); }
  // Visible windows of a class, or of a process if class is null. Layered = see-through ones too.
  public static List<IntPtr> Find(string cls, uint pid, bool layered) {
    var r = new List<IntPtr>();
    EnumWindows((h, p) => {
      var s = new StringBuilder(100); GetClassName(h, s, 100); uint q; GetWindowThreadProcessId(h, out q);
      if (IsWindowVisible(h) && (cls == null ? q == pid && GetWindowText(h, new StringBuilder(9), 9) > 0 : s.ToString() == cls) && (layered || (GetWindowLong(h, -20) & 0x80000) == 0)) r.Add(h);
      return true; }, IntPtr.Zero);
    return r;
  }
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
function Expect($what, $ok) { if ($ok) { "OK $what" } else { "FAIL $what"; $script:bad++ } }
function Main { Get-Process | Where-Object { $_.Name -like "glide*" } | Select-Object -First 1 }
function Glide { $g = Main; if ($g) { [W]::Find([NullString]::Value, $g.Id, $false) | Select-Object -First 1 } }
function Explorer($all) { @([W]::Find("CabinetWClass", 0, $all)) }
# Wait until Glide shows a window with this title; reports the time taken.
function Until($title, $act) {
  $t = [Diagnostics.Stopwatch]::StartNew(); & $act
  while ($t.ElapsedMilliseconds -lt 9000) { $h = Glide; if ($h -and [W]::Text($h) -eq $title) { return [int]$t.ElapsedMilliseconds }; Start-Sleep -Milliseconds 10 }
  $h = Glide; Write-Host "still showing: $(if ($h) { [W]::Text($h) } else { 'nothing' })"
  return -1
}
function Close-Glide { $h = Glide; if ($h) { [W]::PostMessage($h, 0x10, 0, 0) | Out-Null }; Start-Sleep -Milliseconds 900 }
function Gone($what) { Start-Sleep -Milliseconds 700; for ($i = 0; $i -lt 28 -and (Explorer $true).Count; $i++) { Start-Sleep -Milliseconds 200 }; "Explorer gone after ~$(700 + $i * 200) ms"; Expect "no Explorer window left ($what)" ((Explorer $true).Count -eq 0) }

# How Explorer alone behaves, to compare with.
$t = [Diagnostics.Stopwatch]::StartNew(); Start-Process explorer.exe "/select,C:\Windows\System32\notepad.exe"; $last = ""
$sh = New-Object -ComObject Shell.Application
while ($t.ElapsedMilliseconds -lt 9000) {
  $n = @($sh.Windows() | ForEach-Object { "$($_.Document.Folder.Self.Path) state $($_.ReadyState) selected [$(@($_.Document.SelectedItems() | ForEach-Object { $_.Path }) -join ',')] focused [$($_.Document.FocusedItem.Path)]" }) -join "; "
  if ($n -ne $last) { "Explorer alone, $($t.ElapsedMilliseconds) ms: $n"; $last = $n }
  Start-Sleep -Milliseconds 30
}
Explorer $true | ForEach-Object { [W]::PostMessage($_, 0x10, 0, 0) | Out-Null }; Start-Sleep 1

Remove-Item "$env:APPDATA\Glide" -Recurse -Force -ErrorAction SilentlyContinue
# Start from what Glide 0.3 left behind; it must be cleaned up and switched over.
$old = "HKCU:\Software\Classes\Directory\shell"
New-Item "$old\glide\command" -Force | Out-Null; Set-Item $old "glide"; Set-Item "$old\glide\command" '"C:\x\Glide.exe" "%1"'
$we = "HKCU:\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command"
New-Item $we -Force | Out-Null; New-ItemProperty $we -Name DelegateExecute -Value "" | Out-Null
Start-Process $Exe; Start-Sleep 7
Expect "0.3's Win+E change is gone" (-not (Test-Path $we))
Expect "0.3's registry change is gone" (-not (Test-Path "$old\glide") -and (Get-ItemProperty $old -ErrorAction SilentlyContinue)."(default)" -ne "glide")
"start entry: $((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').'Glide files')"
Close-Glide
Expect "closing hides it but keeps it running" ((Main) -and -not (Glide))

# From here on, exactly what sign-in starts.
Get-Process | Where-Object { $_.Name -like "glide*" } | Stop-Process -Force; Start-Sleep 1
Start-Process "$env:LOCALAPPDATA\Programs\Glide\Glide.exe" -ArgumentList "--background --verbose"; Start-Sleep 7
Expect "starts hidden at sign-in" ((Main) -and -not (Glide))
$c0 = (Main).TotalProcessorTime.TotalSeconds; Start-Sleep 5
"hidden: CPU $([math]::Round(((Main).TotalProcessorTime.TotalSeconds - $c0) / 5 * 100, 1))% of one core, memory $([int]((Main).WorkingSet64/1MB)) MB"

$ms = Until "Windows" { Start-Process explorer.exe "C:\Windows" }
Expect "a folder opened by another program lands in Glide ($ms ms)" ($ms -ge 0)
Gone "folder"
Expect "it is in front" ([W]::GetForegroundWindow() -eq (Glide))
Shot "replacefolder"
Close-Glide
$ms = Until "System32" { Start-Process explorer.exe "/select,C:\Windows\System32\notepad.exe" }
Expect "show in folder lands in Glide ($ms ms)" ($ms -ge 0)
Gone "select"
Start-Sleep 2
Shot "replaceselect"
function Selected($what) {
  [System.Windows.Forms.Clipboard]::Clear(); [System.Windows.Forms.SendKeys]::SendWait("^c"); Start-Sleep 1
  $got = [System.Windows.Forms.Clipboard]::GetFileDropList() -join ", "
  Expect "the shown file is selected, $what ($got)" ($got -like "*\notepad.exe")
}
Selected "big folder, command"
Close-Glide
$ms = Until "System32" { [W]::Reveal("C:\Windows\System32\notepad.exe") | Out-Null }
Expect "an app's show in folder lands in Glide ($ms ms)" ($ms -ge 0)
Gone "reveal"
Selected "big folder, app"
Close-Glide
$ms = Until "Windows" { [W]::Reveal("C:\Windows\notepad.exe") | Out-Null }
Gone "reveal small"
Start-Sleep 1; Shot "replacereveal"
Selected "small folder, app"
Close-Glide
$ms = Until (Split-Path $env:USERPROFILE -Leaf) { Start-Process explorer.exe }
Expect "the File Explorer icon opens Glide ($ms ms)" ($ms -ge 0)
Gone "icon"
Close-Glide
function WinE { [W]::keybd_event(0x5B,0,1,0); [W]::keybd_event(0x45,0,0,0); Start-Sleep -Milliseconds 60; [W]::keybd_event(0x45,0,2,0); [W]::keybd_event(0x5B,0,3,0) }
$user = Split-Path $env:USERPROFILE -Leaf
$ms = Until $user { WinE }
Expect "Win+E opens Glide ($ms ms)" ($ms -ge 0)
Gone "Win+E"
Expect "Win+E puts it in front" ([W]::GetForegroundWindow() -eq (Glide))
WinE; Start-Sleep 3
Gone "Win+E again"
Shot "winetwice"
Close-Glide
$ms = Until "Fonts2" { New-Item "$env:TEMP\Fonts2" -ItemType Directory -Force | Out-Null; Invoke-Item "$env:TEMP\Fonts2" }
Expect "double-click on a folder opens Glide ($ms ms)" ($ms -ge 0)

Expect "and it is in front" ([W]::GetForegroundWindow() -eq (Glide))

# Copy in Windows, paste in Glide, and back.
Set-Content "$env:TEMP\from-windows.txt" "hello"
$l = New-Object System.Collections.Specialized.StringCollection; $l.Add("$env:TEMP\from-windows.txt") | Out-Null
[System.Windows.Forms.Clipboard]::SetFileDropList($l); Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait("^v"); Start-Sleep 2
Expect "files copied in Windows paste into Glide" (Test-Path "$env:TEMP\Fonts2\from-windows.txt")
Expect "pasted once" (@(Get-ChildItem "$env:TEMP\Fonts2").Count -eq 1)
[System.Windows.Forms.Clipboard]::Clear()
[System.Windows.Forms.SendKeys]::SendWait("^a"); Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait("^c"); Start-Sleep 1
Expect "files copied in Glide reach Windows" (([System.Windows.Forms.Clipboard]::GetFileDropList() -join "") -like "*Fonts2\from-windows.txt")
Close-Glide

Start-Process explorer.exe "shell:RecycleBinFolder"; Start-Sleep 5
Expect "the Recycle Bin still opens in Explorer, visibly" ((Explorer $false).Count -eq 1)
Shot "recyclebin"
Explorer $true | ForEach-Object { [W]::PostMessage($_, 0x10, 0, 0) | Out-Null }; Start-Sleep 1
[W]::keybd_event(0x10,0,0,0); Start-Process explorer.exe "C:\Windows"; Start-Sleep 4; [W]::keybd_event(0x10,0,2,0)
Expect "holding Shift gives the real Explorer" ((Explorer $false).Count -eq 1)
# Stand-in for the window newer Windows 11 prepares unseen: hidden before Glide
# starts, shown later without ever being created again.
Get-Process | Where-Object { $_.Name -like "glide*" } | Stop-Process -Force
$pre = (Explorer $false)[0]; [W]::ShowWindow($pre, 0) | Out-Null; Start-Sleep 1
Start-Process "$env:LOCALAPPDATA\Programs\Glide\Glide.exe" -ArgumentList "--background --verbose"; Start-Sleep 6
$ms = Until "Windows" { [W]::ShowWindow($pre, 5) | Out-Null }
Expect "a prepared window lands in Glide when shown ($ms ms)" ($ms -ge 0)
Gone "prepared"
Close-Glide
Explorer $true | ForEach-Object { [W]::PostMessage($_, 0x10, 0, 0) | Out-Null }; Start-Sleep 1

Get-Process | Where-Object { $_.Name -like "glide*" } | Stop-Process -Force; Start-Sleep 1
Start-Process explorer.exe "C:\Windows"; Start-Sleep 4
Expect "without Glide running, Explorer opens as usual" ((Explorer $false).Count -eq 1)
Explorer $true | ForEach-Object { [W]::PostMessage($_, 0x10, 0, 0) | Out-Null }
Start-Process $Exe -ArgumentList "--replace off"; Start-Sleep 6
Expect "switching off removes the start entry" (-not (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').'Glide files')
Start-Process explorer.exe "C:\Windows"; Start-Sleep 4
Expect "after switching off, Explorer is back" ((Explorer $false).Count -eq 1)
Close-Glide; Start-Sleep 1
Expect "and closing Glide really ends it" (-not (Main))
Get-Content "$env:APPDATA\Glide\error.log" -ErrorAction SilentlyContinue | Where-Object { $_ -match "ERROR| shell|panick" } | Select-Object -First 200
exit $bad
