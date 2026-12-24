# What a screen reader gets of the message box on Windows, over UI Automation as Narrator does; compare/spoken.mjs
# checks more of it on Linux. After: cargo build --release -p voicaw-app --features drive --example box
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$texts = "$env:TEMP/spoken.json"
'[]' | Set-Content $texts
$app = Start-Process target/release/examples/box.exe $texts -PassThru -RedirectStandardOutput "$env:TEMP/spoken.txt"
$null = $app.Handle
$is = [Windows.Automation.AutomationElement]
function Same($what, $ours, $wanted) {
  if ("$ours" -cne "$wanted") { throw "${what}: '$ours', not '$wanted'" }
  "ok: $what"
}
function Until($what, $there) {
  foreach ($i in 1..100) { $found = & $there; if ($found) { return $found }; Start-Sleep -Milliseconds 100 }
  throw "Not after 10 seconds: $what"
}
try {
  $ours = New-Object Windows.Automation.PropertyCondition $is::ProcessIdProperty, $app.Id
  $window = Until 'a window' { $is::RootElement.FindFirst('Children', $ours) }
  $named = New-Object Windows.Automation.PropertyCondition $is::NameProperty, 'Message'
  $box = Until 'the box' { $window.FindFirst('Descendants', $named) }
  "It is: $($box.Current.ControlType.ProgrammaticName)"
  $value = $box.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
  $text = $box.GetCurrentPattern([Windows.Automation.TextPattern]::Pattern)
  # As a program that listens to speech writes.
  $value.SetValue('Hi <@7>, one two')
  $wanted = 'Hi @Ann Smith, one two'
  $null = Until 'the text' { $text.DocumentRange.GetText(-1).Trim() -ceq $wanted }
  Same 'the text' $text.DocumentRange.GetText(-1).Trim() $wanted
  Same 'its value' $value.Current.Value.Trim() $wanted
  # A word at a time, as Narrator goes: AccessKit has no FindText.
  $range = $text.DocumentRange.Clone()
  $range.MoveEndpointByRange('End', $range, 'Start')
  $range.ExpandToEnclosingUnit('Word')
  $words = @($range.GetText(-1))
  while ($words[-1].Trim() -cne 'one') {
    if ($range.Move('Word', 1) -ne 1 -or $words.Count -gt 20) { throw "No 'one' in: $($words -join '|')" }
    $words += $range.GetText(-1)
  }
  "ok: its words: $($words -join '|')"
  $range.Select()
  $null = Until 'the selection' { $text.GetSelection()[0].GetText(-1) }
  Same 'the selection' $text.GetSelection()[0].GetText(-1).Trim() 'one'
  $place = $range.GetBoundingRectangles()
  if ($place.Count -ne 1 -or $place[0].Width -lt 10) { throw "Where a word is: $place" }
  'ok: where a word is'
} finally {
  if (-not $app.HasExited) { Stop-Process $app }
}
