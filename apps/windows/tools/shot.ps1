# Development: a picture of the Windows app's window, as it is, without bringing it in front of him.
#   apps\windows\tools\shot.ps1 -Out shot.png
# The app is the one built beside this script (apps\windows\build\Airband.exe), found by its full path: never by its
# name, which airband's own CLI shares.
param([Parameter(Mandatory)][string]$Out, [string]$Exe)
# here, not as the default: Windows PowerShell has no $PSScriptRoot yet beside a mandatory parameter
if (-not $Exe) { $Exe = Join-Path $PSScriptRoot "..\build\Airband.exe" }
$Exe = [IO.Path]::GetFullPath($Exe)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class ShotWin {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[ShotWin]::SetProcessDPIAware() | Out-Null
$p = Get-Process | Where-Object { $_.Path -eq $Exe -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $p) { Write-Error "no window of $Exe"; exit 1 }
$r = New-Object ShotWin+R
[ShotWin]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
$bmp = New-Object System.Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$dc = $g.GetHdc()
[ShotWin]::PrintWindow($p.MainWindowHandle, $dc, 2) | Out-Null
$g.ReleaseHdc($dc)
$bmp.Save([IO.Path]::GetFullPath($Out))
"saved $Out $($bmp.Width)x$($bmp.Height)"
