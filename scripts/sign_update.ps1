#requires -Version 7.2
# Sign the fixed set of installable assets on the release machine only.
# Never export secret material. A missing key is a hard error after setup.
[CmdletBinding(DefaultParameterSetName='Sign')]
param(
    [Parameter(ParameterSetName='Init', Mandatory)][switch] $Initialize,
    [Parameter(ParameterSetName='Check', Mandatory)][switch] $Check,
    [Parameter(ParameterSetName='Sign', Mandatory)][string] $Directory
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'The release key uses Windows CNG.' }
$root = Split-Path -Parent $PSScriptRoot
$pin = Join-Path $root 'src/update/public-key.hex'
$keyName = 'OmniArrow.Update.Signing.v1'
$provider = [System.Security.Cryptography.CngProvider]::MicrosoftSoftwareKeyStorageProvider
$exists = [System.Security.Cryptography.CngKey]::Exists($keyName, $provider)
if (-not $exists) {
    if (-not $Initialize -or (Test-Path -LiteralPath $pin)) {
        throw 'The signing key is unavailable. Refusing to create a replacement.'
    }
    $params = [System.Security.Cryptography.CngKeyCreationParameters]::new()
    $params.Provider = $provider
    $params.ExportPolicy = [System.Security.Cryptography.CngExportPolicies]::None
    $params.KeyUsage = [System.Security.Cryptography.CngKeyUsages]::Signing
    $key = [System.Security.Cryptography.CngKey]::Create(
        [System.Security.Cryptography.CngAlgorithm]::ECDsaP256, $keyName, $params)
} else {
    $key = [System.Security.Cryptography.CngKey]::Open($keyName, $provider)
}
try {
    if ($key.IsMachineKey -or $key.IsEphemeral -or $key.ExportPolicy -ne 0 -or
        $key.KeyUsage -ne [System.Security.Cryptography.CngKeyUsages]::Signing -or
        $key.Algorithm.Algorithm -ne 'ECDSA_P256') { throw 'Unexpected key policy.' }
    $public = $key.Export([System.Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
    if ($public.Length -ne 72 -or [BitConverter]::ToUInt32($public,4) -ne 32) {
        throw 'Unexpected P-256 public key.'
    }
    $hex = '04' + [Convert]::ToHexString($public[8..71]).ToLowerInvariant()
    if ($Initialize -and -not (Test-Path -LiteralPath $pin)) {
        [void][IO.Directory]::CreateDirectory((Split-Path -Parent $pin))
        $stream = [IO.File]::Open($pin, [IO.FileMode]::CreateNew)
        try { $stream.Write([Text.Encoding]::ASCII.GetBytes($hex + [char]10)) }
        finally { $stream.Dispose() }
    }
    if ([IO.File]::ReadAllText($pin).Trim() -cne $hex) { throw 'Public key mismatch.' }
    Write-Output 'Verified current-user signing key. Export prohibited. Public pin matches.'
    if ($Initialize -or $Check) { return }

    $dir = (Get-Item -LiteralPath $Directory).FullName
    $versionLine = Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "(\d+\.\d+\.\d+)"$'
    $version = $versionLine.Matches[0].Groups[1].Value
    $names = @(
        'omniarrow.exe'
        "OmniArrow-$version-macos-universal-notarized.zip"
        "OmniArrow-$version-linux-x64.tar.gz"
        "OmniArrow-$version-linux-arm64.tar.gz"
        "OmniArrow-$version-linux-armv7hf.tar.gz"
        "omniarrow_${version}_amd64.deb"
        "omniarrow_${version}_arm64.deb"
        "omniarrow_${version}_armhf.deb"
    )
    $sums = [IO.File]::ReadAllLines((Join-Path $dir 'SHA256SUMS.txt'))
    $assets = foreach ($name in $names) {
        $file = Get-Item -LiteralPath (Join-Path $dir $name)
        if ($file.LinkType -or $file.Length -lt 1 -or $file.Length -gt 128MB) {
            throw "Invalid asset $name"
        }
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($sums -cnotcontains "$hash  $name") { throw "Unverified asset $name" }
        [ordered]@{name=$name;size=$file.Length;sha256=$hash}
    }
    $payload = ConvertTo-Json -Compress -Depth 4 -InputObject ([ordered]@{
        schema='org.omniarrow.desktop/update/1';version=$version;assets=$assets
    })
    $data = [Text.Encoding]::UTF8.GetBytes($payload)
    $ecdsa = [System.Security.Cryptography.ECDsaCng]::new($key)
    try {
        $sha = [System.Security.Cryptography.HashAlgorithmName]::SHA256
        $format = [System.Security.Cryptography.DSASignatureFormat]::IeeeP1363FixedFieldConcatenation
        $signature = $ecdsa.SignData($data, $sha, $format)
        if (-not $ecdsa.VerifyData($data, $signature, $sha, $format)) { throw 'Signature check failed.' }
    } finally { $ecdsa.Dispose() }
    $envelope = ConvertTo-Json -Compress -InputObject ([ordered]@{
        payload=$payload;signature=[Convert]::ToHexString($signature).ToLowerInvariant()
    })
    $output = Join-Path $dir 'OmniArrow-update.json'
    $stream = [IO.File]::Open($output, [IO.FileMode]::CreateNew)
    try { $stream.Write([Text.Encoding]::UTF8.GetBytes($envelope + [char]10)) }
    finally { $stream.Dispose() }
    Write-Output "Signed $version update metadata with $($assets.Count) verified assets."
} finally { $key.Dispose() }
