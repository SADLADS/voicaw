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

# Sharing the screen, then only the app's window. This machine has no graphics card, so it's all the processor.
& target/release/examples/share.exe "$Out/shared-screen.ppm" 1080 60
if ($LASTEXITCODE -ne 0) { throw 'The screen could not be shared' }
& target/release/examples/share.exe "$Out/shared-window.ppm" 720 30 Voicaw
if ($LASTEXITCODE -ne 0) { throw 'The window could not be shared' }

# Closed, it goes on in the tray, and starting it again opens it again.
Add-Type -Namespace Try -Name Windows -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string type, string name);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
'@
function Until($what, $there) {
  foreach ($i in 1..100) { if (& $there) { return "ok: $what" }; Start-Sleep -Milliseconds 100 }
  throw "Not after 10 seconds: $what"
}
function Window { $app.Refresh(); $app.MainWindowHandle }
if ([Try.Windows]::FindWindow('voicaw.tray', 'Voicaw') -eq [IntPtr]::Zero) { throw 'Nothing for the tray' }
$window = Window
if ($window -eq [IntPtr]::Zero) { throw 'No window' }
$null = [Try.Windows]::PostMessage($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
Until 'it closes' { (Window) -eq [IntPtr]::Zero }
Start-Sleep 1
if ($app.HasExited) { throw 'It ended when its window closed' }
"In the tray: $([math]::Round($app.PrivateMemorySize64 / 1MB)) MB"
$second = Start-Process target/release/voicaw.exe -PassThru
$null = $second.Handle
if (-not $second.WaitForExit(10000)) { throw 'Two of them run' }
if ($second.ExitCode -ne 0) { throw "The second ended with code $($second.ExitCode)" }
Until 'starting it again opens it' { (Window) -ne [IntPtr]::Zero }
Stop-Process $app
