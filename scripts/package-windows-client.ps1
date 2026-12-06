# Build the airband client for Windows (the app, apps\windows) as airband.dev serves it, for anyone to install with
# site\install-client.ps1: the program build-windows.ps1 makes, self-contained, in a .zip, with its checksum alone in a
# file of the same name plus .sha256, as package.sh leaves the tower's:
#   dist\airband-client-<version>-windows-x64.zip     (and -arm64, when this computer can build for it)
# then scripts/publish-windows-client.sh publishes them. The version is the Store's (windows-version.ps1): one build, one
# number, wherever it comes from.
#   scripts\package-windows-client.ps1                 every processor this computer can build for
#   scripts\package-windows-client.ps1 -Arch x64       one
#   scripts\package-windows-client.ps1 -Build 140      the version's third number (otherwise the Apple app's build)
# Nothing is signed: there is no code-signing certificate yet. A file downloaded by PowerShell carries no mark that
# it came from the internet, so Windows' SmartScreen does not stop it; one downloaded by a browser would be stopped,
# which is why the site gives a PowerShell line, not a link to the zip.
# Arm64 needs `rustup target add aarch64-pc-windows-msvc` and Visual Studio's MSVC ARM64 build tools (store-windows.ps1
# says which); without them it is left out, and said so.
param([string[]]$Arch = @(), [int]$Build = 0)
$ErrorActionPreference = "Stop"
$Arch = $Arch | ForEach-Object { $_ -split "," } | Where-Object { $_ }
function Tool([scriptblock]$run) { $ErrorActionPreference = "Continue"; & $run 2>&1 | ForEach-Object { "$_" } }
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$version = & (Join-Path $PSScriptRoot "windows-version.ps1") -Build $Build

# which processors this computer can build for
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = if (Test-Path $vswhere) { & $vswhere -latest -products * -property installationPath } else { $null }
$rustTargets = & rustup target list --installed
function CanBuild([string]$a) {
    $triple = if ($a -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
    ($rustTargets -contains $triple) -and $vs -and (Get-ChildItem (Join-Path $vs "VC\Tools\MSVC\*\lib\$a") -Directory -ErrorAction SilentlyContinue)
}
if (-not $Arch) {
    $Arch = @("x64", "arm64") | Where-Object { CanBuild $_ }
    if ($Arch -notcontains "arm64") { "  (no arm64: this computer lacks the aarch64 Rust target or Visual Studio's ARM64 build tools)" }
}
foreach ($a in $Arch) {
    if ($a -ne "x64" -and $a -ne "arm64") { throw "-Arch takes x64 and arm64" }
    if (-not (CanBuild $a)) { throw "this computer cannot build for $a (see the top of this script)" }
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$dist = Join-Path $root "dist"
New-Item -ItemType Directory -Force $dist | Out-Null
foreach ($a in $Arch) {
    "> airband client $version for $a"
    # a folder of its own, emptied first, so no file of another build or processor goes in the zip
    $stage = Join-Path $root "apps\windows\Airband\obj\client\$a"
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    $command = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $PSScriptRoot "build-windows.ps1"), "-Release", $version, "-Out", $stage)
    if ($a -eq "arm64") { $command += "-Arm64" }
    Tool { & powershell @command } | Where-Object { $_ -notmatch "^\s+Compiling " } | Select-Object -Last 3
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    if (-not (Test-Path (Join-Path $stage "Airband.exe"))) { throw "the build left no Airband.exe" }
    Copy-Item LICENSE, NOTICE $stage
    # the installer, beside the program: the client's Update runs this copy (checked with the rest of the zip when the
    # zip was), never one airband.dev serves at the time
    Copy-Item site\install-client.ps1 $stage
    $zip = Join-Path $dist "airband-client-$version-windows-$a.zip"
    if (Test-Path $zip) { Remove-Item -Force $zip }
    # .NET's own zip, which names its entries with forward slashes as every unzip reads them (Windows PowerShell's
    # Compress-Archive writes backslashes)
    [IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip, [IO.Compression.CompressionLevel]::Optimal, $false)
    $sum = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$zip.sha256", "$sum`n")
    "dist\$(Split-Path -Leaf $zip)  $sum  ($([Math]::Round((Get-Item $zip).Length / 1MB)) MB)"
}
