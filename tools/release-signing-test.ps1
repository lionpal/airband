# The PowerShell installers' check of a release (site\install.ps1, site\install-client.ps1: Test-AirbandSignature and
# Get-AirbandDownload, the same code in both), run in Windows PowerShell against a release made up in a temporary
# folder and signed with a throwaway key: never the release key, never airband.dev. Windows PowerShell can check
# Ed25519 with that code but not sign, so tools/release-signing-test.sh makes the release first:
#   sh tools/release-signing-test.sh --for-powershell <folder>
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\release-signing-test.ps1 -Release <folder>
# Only the two functions are taken out of each script and run: nothing is installed and no setting is changed.
param([Parameter(Mandatory)][string]$Release)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$Release = (Resolve-Path $Release).Path
$name = 'airband-1.2.3-x86_64-unknown-linux-gnu.tar.gz'
$signer = (Get-Content -Raw (Join-Path $Release 'signer.key')).Trim()
$someoneElse = (Get-Content -Raw (Join-Path $Release 'someone-else.key')).Trim()
$failed = 0

function ConvertFrom-TestHex([string]$hex) { [byte[]]($(for ($i = 0; $i -lt $hex.Length; $i += 2) { [Convert]::ToByte($hex.Substring($i, 2), 16) })) }

foreach ($installer in 'install.ps1', 'install-client.ps1') {
    # the script's own functions, by its parser: none of the rest of it runs
    $ast = [Management.Automation.Language.Parser]::ParseFile((Join-Path (Join-Path $root 'site') $installer), [ref]$null, [ref]$null)
    foreach ($f in $ast.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -in 'Test-AirbandSignature', 'Get-AirbandDownload' }, $false)) {
        . ([scriptblock]::Create($f.Extent.Text))
    }

    # RFC 8032's first two examples
    $key1 = ConvertFrom-TestHex 'd75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a'
    $sig1 = ConvertFrom-TestHex 'e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b'
    $key2 = ConvertFrom-TestHex '3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c'
    $sig2 = ConvertFrom-TestHex '92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00'
    $bent = [byte[]]$sig2.Clone(); $bent[40] = $bent[40] -bxor 1
    $cases = @(
        @('RFC 8032 example 1 holds', (Test-AirbandSignature $key1 ([byte[]]@()) $sig1), $true),
        @('RFC 8032 example 2 holds', (Test-AirbandSignature $key2 ([byte[]]@(0x72)) $sig2), $true),
        @('another message', (Test-AirbandSignature $key2 ([byte[]]@(0x73)) $sig2), $false),
        @('another key', (Test-AirbandSignature $key1 ([byte[]]@(0x72)) $sig2), $false),
        @('a signature bent by one bit', (Test-AirbandSignature $key2 ([byte[]]@(0x72)) $bent), $false),
        @('a signature too short', (Test-AirbandSignature $key2 ([byte[]]@(0x72)) ([byte[]]$sig2[0..62])), $false)
    )
    foreach ($c in $cases) {
        if ($c[1] -eq $c[2]) { "ok    $installer  $($c[0])" } else { "FAIL  $installer  $($c[0]): got $($c[1])"; $failed = 1 }
    }

    # the made-up release, downloaded from its folder as from airband.dev, by the installer's own function
    function Test-Download([string]$what, [string]$key, [string]$served, [bool]$taken) {
        $to = Join-Path ([IO.Path]::GetTempPath()) ('airband-release-test-' + [Guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory $to | Out-Null
        try {
            $said = ''
            $got = $false
            try { $got = [bool](Get-AirbandDownload $key ([Uri]$served).AbsoluteUri $name 'airband' '1.2.3' $to) } catch { $said = $_.Exception.Message }
            if ($got -eq $taken) { "ok    $installer  $what  $said" } else { "FAIL  $installer  ${what}: wanted taken=$taken, got $got $said"; $script:failed = 1 }
        } finally { Remove-Item -Recurse -Force $to }
    }
    $served = Join-Path ([IO.Path]::GetTempPath()) ('airband-served-' + [Guid]::NewGuid().ToString('N'))
    try {
        Copy-Item -Recurse $Release $served
        Test-Download 'signed, and the file it names' $signer $served $true
        Test-Download 'no key yet: the published checksum' 'unset' $served $true
        Test-Download 'signed with another key' $someoneElse $served $false
        $list = Join-Path $served 'release.json'
        $text = [IO.File]::ReadAllText($list)
        [IO.File]::WriteAllText($list, $text.Replace('"version": "1.2.3"', '"version": "1.2.4"'))
        Test-Download 'the list changed after it was signed' $signer $served $false
        [IO.File]::WriteAllText($list, $text)
        $file = Join-Path $served $name
        $bytes = [IO.File]::ReadAllBytes($file)
        [IO.File]::WriteAllBytes($file, [byte[]]($bytes + [byte]0x78))
        Test-Download 'the file changed, the list as signed' $signer $served $false
        # with its checksum changed too: what taking the server allows, and the reason for the signature
        [IO.File]::WriteAllText("$file.sha256", (Get-FileHash -Algorithm SHA256 $file).Hash.ToLowerInvariant())
        Test-Download 'the file and its checksum changed, the list as signed' $signer $served $false
        [IO.File]::WriteAllBytes($file, $bytes)
        Remove-Item (Join-Path $served 'release.json.sig')
        Test-Download 'no signature served' $signer $served $false
    } finally { Remove-Item -Recurse -Force $served -ErrorAction SilentlyContinue }
}
if ($failed) { exit 1 }
