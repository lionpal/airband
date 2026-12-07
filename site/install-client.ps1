# Puts the airband client on this Windows computer and opens it, in PowerShell:
#   irm https://airband.dev/install-client.ps1 | iex
#   & ([scriptblock]::Create((irm https://airband.dev/install-client.ps1))) -Version 1.3.139
#   & ([scriptblock]::Create((irm https://airband.dev/install-client.ps1))) -To C:\somewhere -NoOpen
# The client is the window to follow and talk to your agents from this PC, as the phone does. It is not the tower:
# the tower is airband itself, on each computer your agents run on (irm https://airband.dev/install.ps1 | iex), and
# the client does not replace it. Run again, this updates the client (and the client's Update runs it for you).
#
# It downloads the current version (or -Version's) from airband.dev, checks it against the list of the version's files
# airband signed (release.json: Get-AirbandDownload, below), closes
# the copy already installed, by its full path, and puts the new one in %LOCALAPPDATA%\Programs\airband with airband in
# the Start menu (-To: another folder, and no Start menu), then opens it (-NoOpen: not). Nothing runs as administrator.
# What the client keeps (its pairings) is not in that folder, so an update keeps it.
# scripts\install-windows.ps1 runs this with -From, to install a build made on this computer the same way.
param([string]$Version, [string]$To, [string]$From, [switch]$NoOpen)

# --- the release's signature: this part is the same in install.ps1 and install-client.ps1 (a test holds them) ---
# Is $Message signed by $Key, as $Signature says? Ed25519 (RFC 8032), worked out here because Windows PowerShell
# 5.1 runs on .NET Framework, which has no Ed25519: the curve's arithmetic on .NET's BigInteger, SHA-512 from .NET.
# It only checks a signature and holds nothing secret, so how long it takes says nothing to anyone.
function Test-AirbandSignature([byte[]]$Key, [byte[]]$Message, [byte[]]$Signature) {
    if ($Key.Length -ne 32 -or $Signature.Length -ne 64) { return $false }
    $p = [bigint]::Pow(2, 255) - 19
    $order = [bigint]::Pow(2, 252) + [bigint]::Parse('27742317777372353535851937790883648493')
    function Get-Mod([bigint]$x) { $r = [bigint]::Remainder($x, $p); if ($r.Sign -lt 0) { $r + $p } else { $r } }
    function Get-Inverse([bigint]$x) { [bigint]::ModPow($x, $p - 2, $p) }
    # bytes, little-endian, read as a number that is never negative
    function Get-Number([byte[]]$bytes) { [bigint]::new([byte[]]($bytes + [byte]0)) }
    $d = Get-Mod ([bigint](-121665) * (Get-Inverse 121666))
    $d2 = Get-Mod ($d * 2)
    $root = [bigint]::ModPow(2, ($p - 1) / 4, $p)
    # a point as X, Y, Z, T (extended coordinates); the same sum doubles a point
    function Add-Point($a, $b) {
        $ya = Get-Mod (($a[1] - $a[0]) * ($b[1] - $b[0]))
        $yb = Get-Mod (($a[1] + $a[0]) * ($b[1] + $b[0]))
        $tt = Get-Mod ($a[3] * $d2 * $b[3])
        $zz = Get-Mod ($a[2] * 2 * $b[2])
        $e1 = $yb - $ya; $f1 = $zz - $tt; $g1 = $zz + $tt; $h1 = $yb + $ya
        @((Get-Mod ($e1 * $f1)), (Get-Mod ($g1 * $h1)), (Get-Mod ($f1 * $g1)), (Get-Mod ($e1 * $h1)))
    }
    function Get-Multiple([bigint]$n, $point) {
        $sum = @([bigint]0, [bigint]1, [bigint]1, [bigint]0)
        while ($n.Sign -gt 0) {
            if (-not $n.IsEven) { $sum = Add-Point $sum $point }
            $point = Add-Point $point $point
            $n = [bigint]::Divide($n, 2)
        }
        $sum
    }
    # the point 32 bytes name, or nothing when they name none
    function Get-Point([byte[]]$bytes) {
        $odd = ($bytes[31] -shr 7) -eq 1
        $y = [bigint]::Remainder((Get-Number $bytes), [bigint]::Pow(2, 255))
        if ($y -ge $p) { return $null }
        $yy = Get-Mod ($y * $y)
        $xx = Get-Mod (($yy - 1) * (Get-Inverse (Get-Mod ($d * $yy + 1))))
        if ($xx.IsZero) { if ($odd) { return $null }; return @([bigint]0, $y, [bigint]1, [bigint]0) }
        $x = [bigint]::ModPow($xx, ($p + 3) / 8, $p)
        if (-not (Get-Mod ($x * $x - $xx)).IsZero) { $x = Get-Mod ($x * $root) }
        if (-not (Get-Mod ($x * $x - $xx)).IsZero) { return $null }
        if ((-not $x.IsEven) -ne $odd) { $x = $p - $x }
        @($x, $y, [bigint]1, (Get-Mod ($x * $y)))
    }
    $base = Get-Point ([byte[]](@(0x58) + @(0x66) * 31))
    $a = Get-Point $Key
    $rBytes = [byte[]]$Signature[0..31]
    $r = Get-Point $rBytes
    $s = Get-Number ([byte[]]$Signature[32..63])
    if ($null -eq $a -or $null -eq $r -or $s -ge $order) { return $false }
    $sha = [Security.Cryptography.SHA512]::Create()
    $k = [bigint]::Remainder((Get-Number $sha.ComputeHash([byte[]]($rBytes + $Key + $Message))), $order)
    # [s]B = R + [k]A, compared as points (each coordinate over Z)
    $left = Get-Multiple $s $base
    $right = Add-Point $r (Get-Multiple $k $a)
    (Get-Mod ($left[0] * $right[2] - $right[0] * $left[2])).IsZero -and (Get-Mod ($left[1] * $right[2] - $right[1] * $left[2])).IsZero
}

# Download $Name from $At into $Folder, and its path once it is the file airband signed as part of $Product
# $Version: the release's list of files (release.json), signed with the key the script holds ($Key, in base64),
# names it with its SHA-256. Never a checksum airband.dev serves on its own: whoever took the server could change
# that with the file. With no key yet ('unset'), the published checksum is all that is checked.
function Get-AirbandDownload([string]$Key, [string]$At, [string]$Name, [string]$Product, [string]$Version, [string]$Folder) {
    $file = Join-Path $Folder $Name
    Invoke-WebRequest -UseBasicParsing "$At/$Name" -OutFile $file
    $got = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLowerInvariant()
    if ($Key -eq 'unset') {
        $wanted = (Invoke-RestMethod -UseBasicParsing "$At/$Name.sha256").Trim().ToLowerInvariant()
        if ($got -ne $wanted) { throw 'The download does not match its checksum, so it was not used.' }
        return $file
    }
    $list = Join-Path $Folder 'release.json'
    $sig = Join-Path $Folder 'release.json.sig'
    try {
        Invoke-WebRequest -UseBasicParsing "$At/release.json" -OutFile $list
        Invoke-WebRequest -UseBasicParsing "$At/release.json.sig" -OutFile $sig
    } catch { throw "airband.dev serves no signed list of the files of $Product $Version, so nothing was installed." }
    $bytes = [IO.File]::ReadAllBytes($list)
    $holds = $false
    try { $holds = Test-AirbandSignature ([Convert]::FromBase64String($Key)) $bytes ([Convert]::FromBase64String([IO.File]::ReadAllText($sig).Trim())) } catch { }
    if (-not $holds) { throw "The list of files airband.dev serves for $Product $Version is not signed by airband, so nothing was installed." }
    $release = [Text.Encoding]::UTF8.GetString($bytes) | ConvertFrom-Json
    if ($release.schema -ne 'airband.release/1' -or $release.product -ne $Product -or $release.version -ne $Version) {
        throw "The signed list airband.dev serves is not the one of $Product $Version, so nothing was installed."
    }
    $wanted = $release.files.$Name
    if (-not $wanted -or $got -ne $wanted) { throw 'The download is not the file airband signed, so it was not used.' }
    $file
}
# --- end of the part that is the same in both ---

function Install-AirbandClient {
    param([string]$Version, [string]$To, [string]$From, [switch]$NoOpen)
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    # the public half of airband's release key (docs/release-signing.md), written here by scripts/release-key.sh;
    # unset before there was one
    $releaseKey = '8HeTpnIQnw2iEOwgSyqGGXffsReRsGz2EnNu0IPF4s8='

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
            # the client's own Update hands it a version it has checked, unpacked
            $said = if ($Version) { "the airband client $Version" } else { 'this build' }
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
            Write-Host "Downloading the airband client $Version"
            $zip = Get-AirbandDownload $releaseKey "https://airband.dev/releases/client/windows/$Version" $name 'airband-client-windows' $Version $here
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
