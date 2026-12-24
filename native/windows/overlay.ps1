# The overlay over something that fills the screen, as compare/overlay.py does on Linux.
# After: cargo build --release -p voicaw-app --example overlay
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Namespace Overlay -Name Windows -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint what, uint x, uint y, uint data, UIntPtr more);
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint what, UIntPtr more);
'@
$null = [Overlay.Windows]::SetProcessDPIAware()
$area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$middle = @([int]($area.Width / 2), [int]($area.Height / 2))
# In the overlay's solid part, its empty one, and where only a higher one is: 200 by 80, 16 from the corner.
$solid = @(($area.Width - 150), ($area.Height - 85))
$empty = @(($area.Width - 150), ($area.Height - 25))
$higher = @(($area.Width - 150), ($area.Height - 165))
$game = 32, 96, 192
$half = 143, 48, 96
$started = @()

function Start-One($kind) {
  $about = New-Object Diagnostics.ProcessStartInfo "$PWD/target/release/examples/overlay.exe", $kind
  $about.UseShellExecute = $false
  $about.RedirectStandardInput = $true
  $about.RedirectStandardOutput = $true
  $one = New-Object Diagnostics.Process
  $one.StartInfo = $about
  $said = [Collections.ArrayList]::Synchronized((New-Object Collections.ArrayList))
  $null = Register-ObjectEvent $one OutputDataReceived -MessageData $said -Action {
    if ($EventArgs.Data) { $null = $Event.MessageData.Add($EventArgs.Data) }
  }
  $null = $one.Start()
  $one.BeginOutputReadLine()
  $script:started += $one
  @{ Process = $one; Said = $said }
}
function Tell($one, $line) { $one.Process.StandardInput.WriteLine($line); $one.Process.StandardInput.Flush() }
function Count($one, $line) { @($one.Said.ToArray() | Where-Object { $_ -ceq $line }).Count }
function Save($name) {
  $picture = New-Object Drawing.Bitmap $area.Width, $area.Height
  [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
  $picture.Save("$PWD/$Out/overlay-$name.png")
}
function Near($at, $wanted) {
  $dot = New-Object Drawing.Bitmap 1, 1
  [Drawing.Graphics]::FromImage($dot).CopyFromScreen($at[0], $at[1], 0, 0, $dot.Size)
  $is = $dot.GetPixel(0, 0)
  [Math]::Abs($is.R - $wanted[0]) -le 3 -and [Math]::Abs($is.G - $wanted[1]) -le 3 -and [Math]::Abs($is.B - $wanted[2]) -le 3
}
function Until($what, $there) {
  foreach ($i in 1..100) { if (& $there) { "ok: $what"; return }; Start-Sleep -Milliseconds 100 }
  Save 'wrong'
  "The game said: $($gameApp.Said -join ', ')"
  "The app said: $($over.Said -join ', ')"
  throw "Not after 10 seconds: $what"
}
function Key([byte[]]$keys) {
  foreach ($key in $keys) { [Overlay.Windows]::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
  [Array]::Reverse($keys)
  foreach ($key in $keys) { [Overlay.Windows]::keybd_event($key, 0, 2, [UIntPtr]::Zero) }
}
function Click {
  $null = [Overlay.Windows]::SetCursorPos($area.Width - 60, $area.Height - 85)
  [Overlay.Windows]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
  [Overlay.Windows]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
}
# Done again until it's come: a window can take a moment to be ready.
# (A block sees the names of who calls it: `Until` has a `$what` of its own.)
function GoesTo($one, $line, $do) {
  $before = Count $one $line
  Until "'$line'" { & $do; Start-Sleep -Milliseconds 200; (Count $one $line) -gt $before }
}

try {
  $over = Start-One 'over'
  Until "the app's own window" { Near $middle (192, 192, 192) }
  $gameApp = Start-One 'game'
  Until 'a game over it' { (Near $middle $game) -and (Near (5, 5) $game) }
  Until 'its shortcut is its own' { Count $over 'missing []' }
  Tell $over 'lock'
  Until 'the overlay over the game, see-through' { (Near $solid $half) -and (Near $empty $game) }
  Save 'locked'
  GoesTo $gameApp 'game click' { Click }
  GoesTo $gameApp 'game a' { Key 0x41 }
  Start-Sleep 1
  Until "it's still there after a click on the game" { Near $solid $half }
  Tell $over 'size 160'
  Until 'higher, from the same corner' { (Near $higher $half) -and (Near $solid $game) }
  Tell $over 'size 80'
  Until 'and as it was' { (Near $solid $half) -and (Near $higher $game) }
  Key 0x11, 0x10, 0x4F
  Until 'unlocked, it covers the screen' { (Near $middle (16, 48, 96)) -and (Near (10, 10) (0, 255, 0)) }
  Save 'unlocked'
  $clicks = (Count $gameApp 'game click') + (Count $gameApp 'game b')
  GoesTo $over 'unlocked click' { Click }
  GoesTo $over 'unlocked b' { Key 0x42 }
  if ($clicks -ne (Count $gameApp 'game click') + (Count $gameApp 'game b')) { throw 'The game got some too' }
  Tell $over 'lock'
  Until 'locked again' { (Near $middle $game) -and (Near $solid $half) }
  GoesTo $gameApp 'game c' { Key 0x43 }
  GoesTo $gameApp 'game click' { Click }
  Tell $over 'close'
  Until 'gone' { Near $solid $game }
  if ((Count $over 'locked click') + (Count $over 'app click')) { throw 'A click for the game came to us' }
} finally {
  foreach ($one in $started) { if (-not $one.HasExited) { $one.Kill() } }
}
