# Install the Windows app (the airband client) built here (scripts\build-windows.ps1) as his own copy: into
# %LOCALAPPDATA%\Programs\airband, with airband in the Start menu, as anyone's is from airband.dev: site\install-client.ps1
# does it, from this build in place of a download. It keeps what it knows where an installed copy always does
# (%LOCALAPPDATA%\dev.airband.windows: his pairings with his computers), and from its first start it takes airband://
# links. A copy run in development is never this one: it is started from apps\windows\build with a data folder of its
# own (AIRBAND_WINDOWS_DIR), behind his windows, and leaves links and notifications to this one.
#   scripts\install-windows.ps1          install, or update the installed copy to this build (opened again if it was open)
#   scripts\install-windows.ps1 -Open    and open it
param([switch]$Open)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$from = Join-Path $root "apps\windows\build"
if (-not (Test-Path (Join-Path $from "Airband.exe"))) { throw "Nothing built: run scripts\build-windows.ps1 first." }
& (Join-Path $root "site\install-client.ps1") -From $from -NoOpen:(-not $Open)
