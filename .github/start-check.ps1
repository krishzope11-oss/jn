# Starts Glide like a user would and fails unless its window really appears.
param([string]$Exe)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$bad = 0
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
  if ($w) { "OK window, memory $([int]($w[0].WorkingSet64/1MB)) MB, responding $($w[0].Responding)" } else { "FAIL no window"; $bad++ }
  Shot ($a -replace "[^a-z]", "")
  if (Test-Path "$env:APPDATA\Glide\error.log") { Get-Content "$env:APPDATA\Glide\error.log" }
  Get-Process | Where-Object { $_.Name -like "glide*" } | Stop-Process -Force
  Start-Sleep 1
}
exit $bad
