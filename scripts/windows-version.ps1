# The Windows app's version, three numbers (1.3.139): the Apple app's, as people see it in both stores
# (apps\apple\project.yml's MARKETING_VERSION, two numbers), then its build number, which only goes up
# (testflight.sh raises it for each upload). The Store's package (store-windows.ps1) and the copy airband.dev serves
# (package-windows-client.ps1) are the same build under the same number.
#   scripts\windows-version.ps1              1.3.139
#   scripts\windows-version.ps1 -Build 140   1.3.140
param([int]$Build = 0)
$ErrorActionPreference = "Stop"
$project = [IO.File]::ReadAllText((Join-Path (Split-Path -Parent $PSScriptRoot) "apps\apple\project.yml"))
$marketing = [regex]::Match($project, 'MARKETING_VERSION: "(\d+)\.(\d+)"')
$appleBuild = [regex]::Match($project, 'CURRENT_PROJECT_VERSION: "(\d+)"')
if (-not $marketing.Success -or -not $appleBuild.Success) { throw "apps\apple\project.yml names no MARKETING_VERSION x.y or CURRENT_PROJECT_VERSION" }
if ($Build -le 0) { $Build = [int]$appleBuild.Groups[1].Value }
"$($marketing.Groups[1].Value).$($marketing.Groups[2].Value).$Build"
