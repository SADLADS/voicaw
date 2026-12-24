# Starts the built app on Windows, waits for its first frame, takes a picture of the screen and
# reports its memory. Fails if it doesn't draw, or doesn't keep running.
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
$env:VOICAW_BENCH = '1'
$clock = [Diagnostics.Stopwatch]::StartNew()
$app = Start-Process target/release/voicaw.exe -PassThru `
  -RedirectStandardOutput "$Out/output.txt" -RedirectStandardError "$Out/errors.txt"
$null = $app.Handle # Or ExitCode stays empty.
while (-not (Select-String -Quiet 'bench first-frame' "$Out/output.txt")) {
  if ($app.HasExited) { Get-Content "$Out/errors.txt"; throw "It ended with code $($app.ExitCode)" }
  if ($clock.Elapsed.TotalSeconds -gt 60) { throw 'Nothing drawn after 60 seconds' }
  Start-Sleep -Milliseconds 20
}
"First frame after $($clock.ElapsedMilliseconds) ms"
Start-Sleep 3
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object Drawing.Bitmap $screen.Width, $screen.Height
[Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
$picture.Save("$PWD/$Out/screen.png")
$app.Refresh()
if ($app.HasExited) { Get-Content "$Out/errors.txt"; throw "It ended with code $($app.ExitCode)" }
"Memory: $([math]::Round($app.PrivateMemorySize64 / 1MB)) MB"
Stop-Process $app
