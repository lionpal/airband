# Build the radio core for Windows, generate its C# module, and build the Windows app (apps/windows), the same
# screens' rules over the same core as the Mac's, drawn with WinUI.
#   scripts\build-windows.ps1            the app, into apps\windows\build (run Airband.exe there)
#   scripts\build-windows.ps1 -Run       and start it
#   scripts\build-windows.ps1 -Arm64     for a Windows on Arm computer
#   scripts\build-windows.ps1 -CoreOnly  the core and its C# module alone (scripts\store-windows.ps1 packages the app)
#   scripts\build-windows.ps1 -Release 1.3.139 -Out <folder>
#                                        the copy airband.dev serves (scripts\package-windows-client.ps1): it carries its
#                                        version, and only a copy that does asks airband.dev for a newer one
# Needs: Rust, the .NET 10 SDK, and uniffi-bindgen-cs at the version the core's UniFFI is:
#   cargo install uniffi-bindgen-cs --git https://github.com/NordSecurity/uniffi-bindgen-cs --tag v0.12.1+v0.32.2
param([switch]$Run, [switch]$Arm64, [switch]$CoreOnly, [string]$Configuration = "Release", [string]$Release = "", [string]$Out = "")
$ErrorActionPreference = "Stop"
# A tool's own messages on its error stream (cargo's progress) are not a failure: its exit code says that. Run from a
# host that captures the script's output, Windows PowerShell would otherwise stop at cargo's first line.
function Tool([scriptblock]$run) { $ErrorActionPreference = "Continue"; & $run 2>&1 | ForEach-Object { "$_" } }
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# the generator must speak the UniFFI the core is built with, or the module calls what is not there
$uniffi = (Select-String -Path Cargo.toml -Pattern '^uniffi = "([^"]+)"').Matches[0].Groups[1].Value
$bindgen = (& uniffi-bindgen-cs --version) -join ""
if ($bindgen -notmatch [regex]::Escape("+v$uniffi")) {
    throw "uniffi-bindgen-cs is $bindgen; the core uses UniFFI $uniffi. Install the uniffi-bindgen-cs made for it (see the top of this script)."
}

$triple = if ($Arm64) { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
$rid = if ($Arm64) { "win-arm64" } else { "win-x64" }
$platform = if ($Arm64) { "ARM64" } else { "x64" }
# where cargo builds, whole: the generator reads the library from there
$rust = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target" }
$generated = Join-Path $root "apps\windows\Generated"
# The app takes a copy of the library, in this checkout: what it runs is what this checkout built. (Two checkouts of
# this repository must not share one cargo folder: cargo knows the repository's own crates by their path inside it,
# so it would take one checkout's build for the other's. Give a second checkout a CARGO_TARGET_DIR of its own.)
# with the phone's listening model (Phonon) run here through ONNX Runtime, where the phone runs it with Core ML
Tool { cargo build --release -p airband-radio --target $triple --features phonon-onnx }
if ($LASTEXITCODE) { exit $LASTEXITCODE }
if (Test-Path $generated) { Remove-Item -Recurse -Force $generated }
New-Item -ItemType Directory -Force $generated | Out-Null
$dll = Join-Path $generated "airband_radio.dll"
Copy-Item (Join-Path $rust "$triple\release\airband_radio.dll") $dll

# the module is read out of the library itself
Tool { uniffi-bindgen-cs --library $dll --out-dir $generated } | Where-Object { $_ -notmatch "CSharpier" }
if ($LASTEXITCODE) { exit $LASTEXITCODE }
# The generator names a type of the core's that a variant of the same name carries (LineMark's NotRead, NoticeHow's
# Withdrawn) as if it were the radio's own. Each name of the radio's module that only the core's defines is the core's.
$radioCs = Join-Path $generated "airband_radio.cs"
$coreCs = Join-Path $generated "airband_core.cs"
$radioText = Get-Content -Raw $radioCs
$coreText = Get-Content -Raw $coreCs
$named = [regex]::Matches($radioText, 'uniffi\.airband_radio\.(\w+)') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique
foreach ($name in $named) {
    $defined = "(?m)^internal (record|enum|class|interface) $name\b"
    if ($radioText -notmatch $defined -and $coreText -match $defined) {
        $radioText = $radioText.Replace("uniffi.airband_radio.$name ", "uniffi.airband_core.$name ")
    }
}
[IO.File]::WriteAllText($radioCs, $radioText)
if ($CoreOnly) { exit 0 }

$out = if ($Out) { $Out } else { Join-Path $root "apps\windows\build" }
$stamp = if ($Release) { @("-p:Version=$Release", "-p:AirbandRelease=$Release") } else { @() }
Tool { dotnet publish apps\windows\Airband\Airband.csproj -c $Configuration -r $rid -p:Platform=$platform -p:AirbandRustTarget="$generated" -o $out --self-contained @stamp }
if ($LASTEXITCODE) { exit $LASTEXITCODE }
# ONNX Runtime, linked into the core for listening, needs the C++ runtime beside it: a copy goes with the app (as
# Microsoft allows), from the Visual Studio this was built with, so a computer without it installed runs it too
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = if (Test-Path $vswhere) { & $vswhere -latest -products * -property installationPath } else { $null }
$crt = if ($vs) { Get-ChildItem (Join-Path $vs "VC\Redist\MSVC\*\$($rid.Substring(4))\Microsoft.VC*.CRT") -Directory -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1 } else { $null }
if (-not $crt) { throw "the C++ runtime to ship beside the core was not found: install Visual Studio's C++ build tools" }
foreach ($dll in "msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll") { Copy-Item (Join-Path $crt.FullName $dll) $out }
Write-Host "Built: $out\Airband.exe"
if ($Run) { Start-Process (Join-Path $out "Airband.exe") }
