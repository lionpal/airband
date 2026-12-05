# Build the Windows app as the Microsoft Store's package, ready to upload in Partner Center: one package for each
# processor, bundled, in apps\windows\store\build\airband_<version>.msixupload. The Store signs what it publishes,
# so nothing here is signed; apps\windows\store\README.md says what to do in Partner Center, once and for each release.
#   scripts\store-windows.ps1                  x64 and arm64, bundled
#   scripts\store-windows.ps1 -Arch x64        one processor (a bundle of one is still uploadable)
#   scripts\store-windows.ps1 -Build 140       the version's third number (otherwise the Apple app's build number)
#   scripts\store-windows.ps1 -Test            also the x64 package under a test identity, laid out to install on
#                                              this computer beside his own copy (Developer Mode): it says how
#   scripts\store-windows.ps1 -Check           and run the Windows App Certification Kit on the bundle (as the Store
#                                              will); it asks to run as administrator
# Needs what scripts\build-windows.ps1 needs, and for arm64 also: rustup target add aarch64-pc-windows-msvc, and
# Visual Studio's "MSVC v143 - VS 2022 C++ ARM64/ARM64EC build tools" (which bring the ARM64 C++ runtime).
#
# The package carries the Windows App SDK inside it (self-contained), as the program install-windows.ps1 installs
# does: the same runtime he runs every day, nothing for the Store to install first, and nothing that changes under
# the app when Microsoft updates the shared runtime. The cost is size (some 30 MB a processor), which the Store does
# not mind.
#
# Who the package is (Package/Identity Name and Publisher, and PublisherDisplayName) is Partner Center's to say, under
# the app's Product identity: apps\windows\store\store.json holds it. Until it is filled in, the packages carry
# placeholders, build and install here, and the Store refuses them.
param([string[]]$Arch = @("x64", "arm64"), [int]$Build = 0, [switch]$Test, [switch]$Check)
$ErrorActionPreference = "Stop"
# started with -File, "-Arch x64,arm64" arrives as one word
$Arch = $Arch | ForEach-Object { $_ -split "," } | Where-Object { $_ }
# A tool's own messages on its error stream (cargo's progress) are not a failure: its exit code says that.
function Tool([scriptblock]$run) { $ErrorActionPreference = "Continue"; & $run 2>&1 | ForEach-Object { "$_" } }
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$store = Join-Path $root "apps\windows\store"
$out = Join-Path $store "build"
$work = Join-Path $root "apps\windows\Airband\obj\store"

# --- who the package is, and its version
$identity = [IO.File]::ReadAllText((Join-Path $store "store.json")) | ConvertFrom-Json
$placeholder = $identity.Name -like "Placeholder*" -or $identity.Publisher -like "CN=00000000-*"
# The version is the Apple app's, as people see it in both stores (project.yml's MARKETING_VERSION, two numbers),
# then its build number, which only goes up (testflight.sh raises it for each upload): the Store, too, takes each
# package only with a version above the last. The fourth number is the Store's own and must be 0.
$project = [IO.File]::ReadAllText((Join-Path $root "apps\apple\project.yml"))
$marketing = [regex]::Match($project, 'MARKETING_VERSION: "(\d+)\.(\d+)"')
$appleBuild = [regex]::Match($project, 'CURRENT_PROJECT_VERSION: "(\d+)"')
if (-not $marketing.Success -or -not $appleBuild.Success) { throw "apps\apple\project.yml names no MARKETING_VERSION x.y or CURRENT_PROJECT_VERSION" }
if ($Build -le 0) { $Build = [int]$appleBuild.Groups[1].Value }
$version = "$($marketing.Groups[1].Value).$($marketing.Groups[2].Value).$Build.0"
"> airband $version for the Store, as $($identity.Name) ($($identity.Publisher))"
if ($placeholder) { "  (placeholders: fill in apps\windows\store\store.json from Partner Center before uploading)" }

# --- the logos Windows and the Store show, at each size and scale, from the Apple app's icon
Add-Type -AssemblyName System.Drawing
$logos = Join-Path $work "logos"
if (Test-Path $logos) { Remove-Item -Recurse -Force $logos }
New-Item -ItemType Directory -Force $logos | Out-Null
$icon = [System.Drawing.Image]::FromFile((Join-Path $root "apps\apple\Resources\Assets.xcassets\AppIcon.appiconset\icon-1024.png"))
$ground = ([System.Drawing.Bitmap]$icon).GetPixel(8, 8)
# The icon drawn into a w x h picture: the whole square for a tile, as the phone's icon is; rounded, as Windows 11
# draws an app's icon, where it stands alone (the Start menu's list, the taskbar, the Store); on the icon's own
# ground, centred, for the wide tile.
function Logo([string]$name, [int]$w, [int]$h, [string]$shape) {
    $bmp = New-Object System.Drawing.Bitmap $w, $h, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $side = [Math]::Min($w, $h)
    $x = [int](($w - $side) / 2)
    $y = [int](($h - $side) / 2)
    if ($shape -eq "round") {
        $square = New-Object System.Drawing.Bitmap $side, $side
        $s = [System.Drawing.Graphics]::FromImage($square)
        $s.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $s.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $s.DrawImage($icon, 0, 0, $side, $side)
        $s.Dispose()
        $r = [Math]::Max(2.0, $side * 0.18)
        $path = New-Object System.Drawing.Drawing2D.GraphicsPath
        $path.AddArc(0, 0, 2 * $r, 2 * $r, 180, 90)
        $path.AddArc($side - 2 * $r, 0, 2 * $r, 2 * $r, 270, 90)
        $path.AddArc($side - 2 * $r, $side - 2 * $r, 2 * $r, 2 * $r, 0, 90)
        $path.AddArc(0, $side - 2 * $r, 2 * $r, 2 * $r, 90, 90)
        $path.CloseFigure()
        $g.FillPath((New-Object System.Drawing.TextureBrush $square), $path)
        $square.Dispose()
    } else {
        $g.Clear($ground)
        $g.DrawImage($icon, $x, $y, $side, $side)
    }
    $g.Dispose()
    $bmp.Save((Join-Path $logos "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}
$scales = 100, 125, 150, 200, 400
foreach ($scale in $scales) {
    $k = $scale / 100
    Logo "Square44x44Logo.scale-$scale" ([Math]::Round(44 * $k)) ([Math]::Round(44 * $k)) "round"
    Logo "StoreLogo.scale-$scale" ([Math]::Round(50 * $k)) ([Math]::Round(50 * $k)) "round"
    Logo "Square150x150Logo.scale-$scale" ([Math]::Round(150 * $k)) ([Math]::Round(150 * $k)) "square"
    Logo "SmallTile.scale-$scale" ([Math]::Round(71 * $k)) ([Math]::Round(71 * $k)) "square"
    Logo "LargeTile.scale-$scale" ([Math]::Round(310 * $k)) ([Math]::Round(310 * $k)) "square"
    Logo "Wide310x150Logo.scale-$scale" ([Math]::Round(310 * $k)) ([Math]::Round(150 * $k)) "wide"
}
# the taskbar's and the Start menu's own sizes, on any ground (unplated) and on a light one
foreach ($size in 16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256) {
    foreach ($form in "", "_altform-unplated", "_altform-lightunplated") { Logo "Square44x44Logo.targetsize-$size$form" $size $size "round" }
}
$icon.Dispose()

# --- the manifest, filled in for each processor
$template = [IO.File]::ReadAllText((Join-Path $store "Package.appxmanifest"))
function Manifest([string]$processor, $who, [string]$folder) {
    $text = $template.Replace("{{Name}}", $who.Name).Replace("{{Publisher}}", [Security.SecurityElement]::Escape($who.Publisher)).
        Replace("{{PublisherDisplayName}}", [Security.SecurityElement]::Escape($who.PublisherDisplayName)).
        Replace("{{Version}}", $version).Replace("{{Architecture}}", $processor)
    if ($text -match "\{\{\w") { throw "Package.appxmanifest has a {{...}} this script does not fill in" }
    if ($who.DisplayName) { $text = $text.Replace("<DisplayName>airband</DisplayName>", "<DisplayName>$($who.DisplayName)</DisplayName>") }
    $file = Join-Path $folder "Package.appxmanifest"
    New-Item -ItemType Directory -Force $folder | Out-Null
    [IO.File]::WriteAllText($file, $text)
    $file
}
# A copy to try on this computer (-Test): an identity of its own, so it installs beside the Store's and his own copy
# and changes neither. It is installed from its files, unpacked, as Developer Mode allows: Windows installs no
# unsigned package that a notification can start, and a certificate of our own would have to be trusted by the
# whole computer.
$tester = [pscustomobject]@{ Name = "airband.StoreTest"; Publisher = "CN=airband store test"
    PublisherDisplayName = "airband store test"; DisplayName = "airband (Store test)" }

# the C++ runtime the core needs, as build-windows.ps1 finds it
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = if (Test-Path $vswhere) { & $vswhere -latest -products * -property installationPath } else { $null }
$generated = Join-Path $root "apps\windows\Generated"

# One package, its .msix returned (the build's own lines are shown on the way): the app published as a package for
# one processor, under one identity, built apart from the program build-windows.ps1 makes (an obj and bin of its
# own), so neither takes the other's files.
function Package([string]$a, $who, [string]$name, $crt) {
    $rid = "win-$a"
    $platform = if ($a -eq "arm64") { "ARM64" } else { "x64" }
    $folder = Join-Path $work $name
    if (Test-Path $folder) { Remove-Item -Recurse -Force $folder }
    $manifest = Manifest $a $who $folder
    Tool { dotnet publish apps\windows\Airband\Airband.csproj -c Release -r $rid -p:Platform=$platform --self-contained `
        -p:AirbandRustTarget="$generated" -p:WindowsPackageType=MSIX -p:GenerateAppxPackageOnBuild=true `
        -p:AppxPackageSigningEnabled=false -p:AppxBundle=Never -p:UapAppxPackageBuildMode=SideloadOnly `
        -p:AirbandAppxManifest="$manifest" -p:AirbandStoreLogos="$logos" -p:AirbandCrt="$($crt.FullName)" `
        -p:IntermediateOutputPath="obj\store\$rid\" -p:OutputPath="bin\store\$rid\" -p:AppxPackageDir="$folder\package\\" } |
        Where-Object { $_ -notmatch "mspdbcmf" } | ForEach-Object { Write-Host $_ }
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    $msix = Get-ChildItem -Recurse (Join-Path $folder "package") -Filter *.msix | Select-Object -First 1
    if (-not $msix) { throw "no .msix was made for $a" }
    $msix
}

# --- what each processor needs, all of it seen before anything is built
$crts = @{}
$rustTargets = & rustup target list --installed
foreach ($a in $Arch) {
    if ($a -ne "x64" -and $a -ne "arm64") { throw "-Arch takes x64 and arm64" }
    $triple = if ($a -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
    if ($rustTargets -notcontains $triple) { throw "Rust cannot build for $($a): rustup target add $triple" }
    if (-not ($vs -and (Get-ChildItem (Join-Path $vs "VC\Tools\MSVC\*\lib\$a") -Directory -ErrorAction SilentlyContinue))) {
        throw "Visual Studio has no C++ build tools for $($a): Visual Studio Installer, Modify, Individual components, MSVC v143 C++ $a build tools (see the top of this script)"
    }
    $crts[$a] = if ($vs) { Get-ChildItem (Join-Path $vs "VC\Redist\MSVC\*\$a\Microsoft.VC*.CRT") -Directory -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1 } else { $null }
    if (-not $crts[$a]) { throw "the $a C++ runtime to ship beside the core was not found: it comes with Visual Studio's C++ build tools for $a" }
}

# --- each processor's package
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
$packages = Join-Path $out "packages"
New-Item -ItemType Directory -Force $packages | Out-Null
foreach ($a in $Arch) {
    $arm = $a -eq "arm64"
    $crt = $crts[$a]
    "> $a"
    # the core and its C# module, for this processor
    $core = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $PSScriptRoot "build-windows.ps1"), "-CoreOnly")
    if ($arm) { $core += "-Arm64" }
    Tool { & powershell @core } | Where-Object { $_ -notmatch "^\s+Compiling " }
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    $msix = Package $a $identity $a $crt
    Copy-Item $msix.FullName (Join-Path $packages "airband_$($version)_$a.msix")
    "  airband_$($version)_$a.msix, $([Math]::Round($msix.Length / 1MB)) MB"
    if ($Test -and $a -eq "x64") {
        $testPackage = (Package $a $tester "test" $crt).FullName
    }
}

# --- the bundle, and the upload Partner Center takes (the bundle zipped, as Visual Studio makes it)
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1
if (-not $sdk) { throw "makeappx.exe was not found: install the Windows SDK (Visual Studio Installer, Individual components, Windows 11 SDK)" }
$bundle = Join-Path $out "airband_$version.msixbundle"
Tool { & $sdk.FullName bundle /o /bv $version /d $packages /p $bundle } | Select-String -NotMatch "^\s*$" | Select-Object -Last 1
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$upload = Join-Path $out "airband_$version.msixupload"
Compress-Archive -Path $bundle -DestinationPath "$upload.zip" -Force
Move-Item -Force "$upload.zip" $upload
"Built: $upload"
if ($Test) {
    if (-not $testPackage) { throw "-Test makes the x64 package: build with -Arch x64" }
    $layout = Join-Path $out "test"
    Tool { & $sdk.FullName unpack /o /p $testPackage /d $layout } | Select-Object -Last 1
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    "Test copy: $layout"
    "  install: Add-AppxPackage -Register '$layout\AppxManifest.xml'"
    "  remove:  Get-AppxPackage airband.StoreTest | Remove-AppxPackage"
}

# --- the checks the Store runs on an upload, here first
if ($Check) {
    $appcert = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\App Certification Kit\appcert.exe"
    if (-not (Test-Path $appcert)) { throw "the Windows App Certification Kit is not installed (it comes with the Windows SDK)" }
    $report = Join-Path $out "certification.xml"
    Start-Process $appcert -Verb RunAs -Wait -ArgumentList "test", "-appxpackagepath", "`"$bundle`"", "-reportoutputpath", "`"$report`""
    if (Test-Path $report) {
        $result = ([xml][IO.File]::ReadAllText($report)).REPORT.OVERALL_RESULT
        "Certification: $result ($report)"
    } else { "Certification: no report (was the administrator prompt refused?)" }
}
