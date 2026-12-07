# Puts airband on this Windows computer and starts it, in PowerShell:
#   irm https://airband.dev/install.ps1 | iex
#   & ([scriptblock]::Create((irm https://airband.dev/install.ps1))) -NoRelay
#   & ([scriptblock]::Create((irm https://airband.dev/install.ps1))) -NoStartAtLogin
# It downloads the current release from airband.dev, checks it against the list of the release's files airband signed
# (release.json: Get-AirbandDownload, below), and runs
# `airband start`, which copies it to %USERPROFILE%\.airband\bin, asks whether it starts each time you sign in to
# Windows (return: yes), and shows a code for your phone. Nothing runs as administrator.
param([switch]$NoRelay, [switch]$NoStartAtLogin)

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

function Install-Airband {
    param([switch]$NoRelay, [switch]$NoStartAtLogin)
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    # the public half of airband's release key (docs/release-signing.md), written here by scripts/release-key.sh;
    # unset before there was one
    $releaseKey = '8HeTpnIQnw2iEOwgSyqGGXffsReRsGz2EnNu0IPF4s8='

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
    $at = "https://airband.dev/releases/$version"

    $here = Join-Path ([IO.Path]::GetTempPath()) ("airband-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $here | Out-Null
    try {
        Write-Host "Downloading airband $version"
        $zip = Get-AirbandDownload $releaseKey $at $name 'airband' $version $here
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
