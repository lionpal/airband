# Puts the airband client on this Windows computer and opens it, in PowerShell:
#   irm https://airband.dev/install-client.ps1 | iex
#   & ([scriptblock]::Create((irm https://airband.dev/install-client.ps1))) -Version 1.3.139
#   & ([scriptblock]::Create((irm https://airband.dev/install-client.ps1))) -To C:\somewhere -NoOpen
# The client is the window to follow and talk to your agents from this PC, as the phone does. It is not the tower:
# the tower is airband itself, on each computer your agents run on (irm https://airband.dev/install.ps1 | iex), and
# the client does not replace it. Run again, this updates the client (and the client's Update runs it for you).
#
# It downloads the current version (or -Version's) from airband.dev, checks it against its published checksum, closes
# the copy already installed, by its full path, and puts the new one in %LOCALAPPDATA%\Programs\airband with airband in
# the Start menu (-To: another folder, and no Start menu), then opens it (-NoOpen: not). Nothing runs as administrator.
# What the client keeps (its pairings) is not in that folder, so an update keeps it.
# scripts\install-windows.ps1 runs this with -From, to install a build made on this computer the same way.
param([string]$Version, [string]$To, [string]$From, [switch]$NoOpen)

function Install-AirbandClient {
    param([string]$Version, [string]$To, [string]$From, [switch]$NoOpen)
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $installed = Join-Path $env:LOCALAPPDATA 'Programs\airband'
    if (-not $To) { $To = $installed }
    $To = [IO.Path]::GetFullPath($To)
    $own = $To.TrimEnd('\') -eq $installed.TrimEnd('\')
    $exe = Join-Path $To 'Airband.exe'
    # what is there goes, so no file of an older build is left beside the new ones: never a folder that is not the
    # client's own
    if ((Test-Path $To) -and -not (Test-Path $exe) -and (Get-ChildItem -Force $To | Select-Object -First 1)) {
        throw "$To has other files in it and no airband client, so nothing was put there."
    }

    $here = Join-Path ([IO.Path]::GetTempPath()) ('airband-client-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $here | Out-Null
    try {
        if ($From) {
            if (-not (Test-Path (Join-Path $From 'Airband.exe'))) { throw "$From has no Airband.exe." }
            $files = $From
            $said = 'this build'
        } else {
            # the chip Windows itself runs on: a 32-bit or emulated PowerShell says the chip it pretends to be, and the
            # real one is in PROCESSOR_ARCHITEW6432
            $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
            if ($arch -ne 'AMD64' -and $arch -ne 'ARM64') { throw "There is no airband client for a $arch computer." }
            if (-not $Version) {
                $Version = (Invoke-RestMethod -UseBasicParsing 'https://airband.dev/releases/client/windows/latest.json').version
                if (-not $Version) { throw 'airband.dev did not say which version of the client is current. Try again later.' }
            }
            $chip = 'x64'
            $at = "https://airband.dev/releases/client/windows/$Version/airband-client-$Version-windows"
            # Windows on Arm takes an Arm build where there is one, and otherwise runs the x64 one, emulated
            if ($arch -eq 'ARM64') {
                try { Invoke-WebRequest -UseBasicParsing -Method Head "$at-arm64.zip.sha256" | Out-Null; $chip = 'arm64' } catch { }
            }
            $name = "airband-client-$Version-windows-$chip.zip"
            $at = "$at-$chip.zip"
            Write-Host "Downloading the airband client $Version"
            $zip = Join-Path $here $name
            Invoke-WebRequest -UseBasicParsing $at -OutFile $zip
            $wanted = (Invoke-RestMethod -UseBasicParsing "$at.sha256").Trim().ToLowerInvariant()
            $got = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
            if ($got -ne $wanted) { throw 'The download does not match its checksum, so it was not used.' }
            $files = Join-Path $here 'client'
            Expand-Archive -Path $zip -DestinationPath $files -Force
            # PowerShell's download carries no mark that it came from the internet, so nothing in it is blocked; this
            # clears one all the same, should a copy of the zip ever arrive with it
            Get-ChildItem -Recurse -File $files | Unblock-File
            $said = "the airband client $Version"
        }

        # the copy there is let go of first, by its full path: the tower's own command is airband.exe too, so never by
        # name. Its window closed only hides it (it keeps running by the clock), so it is stopped if it stays.
        $running = @(Get-Process | Where-Object { $_.Path -eq $exe })
        foreach ($p in $running) { $p.CloseMainWindow() | Out-Null }
        foreach ($p in $running) { if (-not $p.WaitForExit(5000)) { Stop-Process -Id $p.Id -Force; $p.WaitForExit() } }

        if (Test-Path $To) { Remove-Item -Recurse -Force $To }
        New-Item -ItemType Directory -Force $To | Out-Null
        Copy-Item -Recurse -Force (Join-Path $files '*') $To

        if ($own) {
            $shell = New-Object -ComObject WScript.Shell
            $link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'airband.lnk'))
            $link.TargetPath = $exe
            $link.WorkingDirectory = $To
            $link.IconLocation = (Join-Path $To 'Assets\airband.ico')
            $link.Description = 'airband client: follow and talk to your agents'
            $link.Save()
        }
        Write-Host "Installed $said in $To$(if ($own) { ', with airband in the Start menu' })."
        Write-Host 'This is the client, to follow and talk to your agents. A computer your agents run on needs the tower:'
        Write-Host '  irm https://airband.dev/install.ps1 | iex'
        # opened, unless he said not to; a copy that was running is opened again all the same
        if (-not $NoOpen -or $running) { Start-Process $exe }
    }
    finally {
        Remove-Item -Recurse -Force $here -ErrorAction SilentlyContinue
    }
}

# read whole before any of it runs: a download cut short defines nothing and runs nothing
Install-AirbandClient -Version $Version -To $To -From $From -NoOpen:$NoOpen
