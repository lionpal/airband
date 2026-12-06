# Puts airband on this Windows computer and starts it, in PowerShell:
#   irm https://airband.dev/install.ps1 | iex
#   & ([scriptblock]::Create((irm https://airband.dev/install.ps1))) -NoRelay
#   & ([scriptblock]::Create((irm https://airband.dev/install.ps1))) -NoStartAtLogin
# It downloads the current release from airband.dev, checks it against its published checksum, and runs
# `airband start`, which copies it to %USERPROFILE%\.airband\bin, asks whether it starts each time you sign in to
# Windows (return: yes), and shows a code for your phone. Nothing runs as administrator.
param([switch]$NoRelay, [switch]$NoStartAtLogin)

function Install-Airband {
    param([switch]$NoRelay, [switch]$NoStartAtLogin)
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    # the chip Windows itself runs on: a 32-bit or emulated PowerShell says the chip it pretends to be, and the
    # real one is in PROCESSOR_ARCHITEW6432
    $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    switch ($arch) {
        'ARM64' { $chip = 'aarch64' }
        'AMD64' { $chip = 'x86_64' }
        default { throw "There is no airband for a $arch computer yet." }
    }

    $latest = Invoke-RestMethod -UseBasicParsing 'https://airband.dev/releases/latest.json'
    $version = $latest.version
    if (-not $version) { throw 'airband.dev did not say which version is current. Try again later.' }
    $name = "airband-$version-$chip-pc-windows-msvc.zip"
    $at = "https://airband.dev/releases/$version/$name"

    $here = Join-Path ([IO.Path]::GetTempPath()) ("airband-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $here | Out-Null
    try {
        Write-Host "Downloading airband $version"
        $zip = Join-Path $here $name
        Invoke-WebRequest -UseBasicParsing $at -OutFile $zip
        $wanted = (Invoke-RestMethod -UseBasicParsing "$at.sha256").Trim().ToLowerInvariant()
        $got = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
        if ($got -ne $wanted) { throw 'The download does not match its checksum, so it was not used.' }
        Expand-Archive -Path $zip -DestinationPath $here -Force
        $exe = Join-Path $here 'airband.exe'
        Unblock-File $exe

        # `airband start` copies it to %USERPROFILE%\.airband\bin; that folder goes on the PATH of every new window,
        # so `airband` works by name
        $bin = Join-Path $env:USERPROFILE '.airband\bin'
        $path = [Environment]::GetEnvironmentVariable('Path', 'User')
        $parts = @($path -split ';' | Where-Object { $_ })
        if ($parts -notcontains $bin) {
            [Environment]::SetEnvironmentVariable('Path', (@($parts) + $bin) -join ';', 'User')
        }
        if (($env:Path -split ';') -notcontains $bin) { $env:Path = "$env:Path;$bin" }

        if ($NoRelay) { & $exe relay off; if ($LASTEXITCODE -ne 0) { throw 'airband could not turn the relay off.' } }
        if ($NoStartAtLogin) { & $exe start --no-start-at-login } else { & $exe start }
    }
    finally {
        Remove-Item -Recurse -Force $here -ErrorAction SilentlyContinue
    }
}

# read whole before any of it runs: a download cut short defines nothing and runs nothing
Install-Airband -NoRelay:$NoRelay -NoStartAtLogin:$NoStartAtLogin
