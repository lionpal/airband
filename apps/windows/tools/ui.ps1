# Development: work the Windows app as a person would, through UI Automation, without bringing it in front of him.
#   apps\windows\tools\ui.ps1 -List                     every named element: its kind and name
#   apps\windows\tools\ui.ps1 -Name "Try the demo"      click a button (or a link)
#   apps\windows\tools\ui.ps1 -Name "Grid" -Toggle      turn a toggle
#   apps\windows\tools\ui.ps1 -Name "demo site 1, waiting on you" -Select    pick a row
#   apps\windows\tools\ui.ps1 -Name "message demo site 1" -Type "hello"      set a text box's text
#   apps\windows\tools\ui.ps1 -Stop | -Start            stop or start the app built beside this script
# The app is found by its full path, never by its name: airband's own CLI is airband.exe too.
param([string]$Name, [switch]$Toggle, [switch]$Select, [switch]$Expand, [string]$Type, [switch]$List, [switch]$Stop, [switch]$Start,
      [string]$Exe = (Join-Path $PSScriptRoot "..\build\Airband.exe"))
$Exe = [IO.Path]::GetFullPath($Exe)
if ($Stop) { Get-Process | Where-Object { $_.Path -eq $Exe } | Stop-Process -Force; "stopped"; exit }
# it opens behind his windows and never takes his keyboard (the app reads AIRBAND_DEV_BEHIND)
if ($Start) { $env:AIRBAND_DEV_BEHIND = "1"; Start-Process $Exe; Start-Sleep -Seconds 6; "started"; exit }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$p = Get-Process | Where-Object { $_.Path -eq $Exe -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $p) { Write-Error "no window of $Exe"; exit 1 }
$root = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
$scope = [System.Windows.Automation.TreeScope]::Descendants
if ($List) {
  foreach ($e in $root.FindAll($scope, [System.Windows.Automation.Condition]::TrueCondition)) {
    $n = $e.Current.Name
    if ($n) { "$($e.Current.ControlType.ProgrammaticName.Replace('ControlType.', '')) | $n" }
  }
  exit
}
$cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $Name)
$e = $root.FindFirst($scope, $cond)
if (-not $e) { Write-Error "not found: $Name"; exit 1 }
if ($Type) { $e.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($Type) }
elseif ($Select) { $e.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select() }
elseif ($Toggle) { $e.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle() }
elseif ($Expand) { $e.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand() }
else { $e.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }
"done: $Name"
