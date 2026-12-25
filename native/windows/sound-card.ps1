# For GitHub's machines, which have no sound card and are thrown away after: installs a pretend one, Scream.
# Not for a computer you use.
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Only for GitHub' }
$folder = Join-Path $env:RUNNER_TEMP 'scream'
New-Item -ItemType Directory $folder | Out-Null
$file = "$folder/scream.zip"
Invoke-WebRequest 'https://github.com/duncanthrax/scream/releases/download/4.0/Scream4.0.zip' -OutFile $file
$expected = 'FA33E25F9A46C61E4E0CD83362C51C3D2A45C6FE4091AAD7507E240E40F1A520'
if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $expected) { throw 'Not the file that was looked at' }
Expand-Archive $file $folder
# What's played would go out to the network: only to this machine.
$key = 'HKLM:\SYSTEM\CurrentControlSet\Services\Scream\Options'
New-Item -Force $key | Out-Null
New-ItemProperty $key -Name UnicastIPv4 -Value '127.0.0.1' | Out-Null
# Windows asks whether to trust who made it, unless it already does.
$driver = "$folder/Install/driver/x64"
$store = [Security.Cryptography.X509Certificates.X509Store]::new('TrustedPublisher', 'LocalMachine')
$store.Open('ReadWrite')
$store.Add((Get-AuthenticodeSignature "$driver/Scream.sys").SignerCertificate)
$store.Close()
# It was signed until July 2023, without saying when: Windows would ask about that too, and nobody's there to answer.
# Whatever sets the clock right meanwhile brings the question back, so those wait, and it's tried again.
Stop-Service w32time, vmictimesync -Force -ErrorAction SilentlyContinue
foreach ($try in 1..3) {
  $now = Get-Date
  $clock = [Diagnostics.Stopwatch]::StartNew()
  Set-Date '2023-07-04' | Out-Null
  try {
    $install = Start-Process "$folder/Install/helpers/devcon-x64.exe" -ArgumentList 'install', "$driver/Scream.inf", '*Scream' -PassThru -NoNewWindow
    $null = $install.Handle
    $done = $install.WaitForExit(30000)
  } finally { Set-Date ($now + $clock.Elapsed) | Out-Null }
  if ($done) { break }
  "Try ${try}: Windows is asking something"
  $install.Kill()
}
if (-not $done) { throw 'Windows is asking something' }
if ($install.ExitCode -ne 0) { throw "devcon ended with $($install.ExitCode)" }
Start-Service Audiosrv
foreach ($i in 1..50) {
  $found = Get-PnpDevice -Class AudioEndpoint -Status OK -ErrorAction SilentlyContinue
  if ($found) { $found | Format-Table FriendlyName, Status; exit 0 }
  Start-Sleep -Milliseconds 200
}
Get-PnpDevice -Class MEDIA -ErrorAction SilentlyContinue | Format-Table FriendlyName, Status, Problem
throw 'No speakers appeared'
