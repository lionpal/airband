# Install the Windows app built here (scripts\build-windows.ps1) as his own copy: into
# %LOCALAPPDATA%\Programs\airband, with airband in the Start menu. It keeps what it knows where an installed copy
# always does (%LOCALAPPDATA%\dev.airband.windows: his pairings with his computers), and from its first start it
# takes airband:// links and opens at sign-in (Settings turns that off). A copy run in development is never this
# one: it is started from apps\windows\build with a data folder of its own (AIRBAND_WINDOWS_DIR), behind his windows,
# and leaves links, notifications and sign-in to this one.
#   scripts\install-windows.ps1          install, or update the installed copy to this build
#   scripts\install-windows.ps1 -Open    and open it
param([switch]$Open)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$from = Join-Path $root "apps\windows\build"
if (-not (Test-Path (Join-Path $from "Airband.exe"))) { throw "Nothing built: run scripts\build-windows.ps1 first." }
$to = Join-Path $env:LOCALAPPDATA "Programs\airband"
$exe = Join-Path $to "Airband.exe"

# the installed copy is let go of first, by its full path (airband's own CLI is airband.exe too, so never by name)
$running = Get-Process | Where-Object { $_.Path -eq $exe }
foreach ($p in $running) { $p.CloseMainWindow() | Out-Null }
foreach ($p in $running) { if (-not $p.WaitForExit(5000)) { Stop-Process -Id $p.Id -Force } }

# what was installed before goes, so no file of an older build is left beside the new ones
if (Test-Path $to) { Remove-Item -Recurse -Force $to }
New-Item -ItemType Directory -Force $to | Out-Null
Copy-Item -Recurse -Force (Join-Path $from "*") $to

$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath("Programs")) "airband.lnk"))
$link.TargetPath = $exe
$link.WorkingDirectory = $to
$link.IconLocation = (Join-Path $to "Assets\airband.ico")
$link.Description = "airband"
$link.Save()

"Installed: $exe"
if ($Open -or $running) { Start-Process $exe }
