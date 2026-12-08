#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Checksums,
    [Parameter(Mandatory)][string]$BaseUrl,
    [Parameter(Mandatory)][string]$OutputDirectory
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
# Restrict characters so URLs cannot escape Ruby strings or YAML quoted scalars.
if ($BaseUrl -cnotmatch '^https://[A-Za-z0-9][A-Za-z0-9.-]*(?::[0-9]+)?(?:/[A-Za-z0-9._~%+-]+)*/?$') {
    throw 'BaseUrl must be an HTTPS artifact directory without query, fragment, or quoting characters.'
}
$hashes = @{}
foreach ($line in Get-Content -LiteralPath $Checksums) {
    if ([string]::IsNullOrWhiteSpace($line)) { continue }
    if ($line -cnotmatch '^([a-fA-F0-9]{64})  ([A-Za-z0-9._-]+)$') {
        throw "Invalid checksum line: $line"
    }
    $name = $Matches[2]
    if ($hashes.ContainsKey($name)) { throw "Duplicate checksum: $name" }
    $hashes[$name] = $Matches[1].ToLowerInvariant()
}
$targets = [ordered]@{
    WIN_X64_SHA = 'x86_64-pc-windows-msvc.zip'
    WIN_ARM64_SHA = 'aarch64-pc-windows-msvc.zip'
    MAC_X64_SHA = 'x86_64-apple-darwin.tar.gz'
    MAC_ARM64_SHA = 'aarch64-apple-darwin.tar.gz'
    LINUX_X64_SHA = 'x86_64-unknown-linux-musl.tar.gz'
    LINUX_ARM64_SHA = 'aarch64-unknown-linux-musl.tar.gz'
}
$tokens = @{ BASE_URL = $BaseUrl.TrimEnd('/') }
$artifactDirectory = Split-Path (Resolve-Path -LiteralPath $Checksums).ProviderPath -Parent
foreach ($key in $targets.Keys) {
    $name = 'cdf-2.0.0-' + $targets[$key]
    if (-not $hashes.ContainsKey($name)) { throw "Missing checksum: $name" }
    $hash = $hashes[$name]
    if ($hash -match '^([a-f0-9])\1{63}$') { throw "Placeholder checksum: $name" }
    $archive = Join-Path $artifactDirectory $name
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ine $hash) {
        throw "Archive SHA256 mismatch: $name"
    }
    $tokens[$key] = if ($key.StartsWith('WIN_')) { $hash.ToUpperInvariant() } else { $hash }
}
$root = Split-Path $PSScriptRoot -Parent
$templates = @(
    (Join-Path $root 'packaging/homebrew/cdf.rb.in'),
    (Join-Path $root 'packaging/winget/cdf.installer.yaml.in'),
    (Join-Path $root 'packaging/winget/cdf.locale.en-US.yaml.in'),
    (Join-Path $root 'packaging/winget/cdf.yaml.in')
)
[IO.Directory]::CreateDirectory([IO.Path]::GetFullPath($OutputDirectory)) | Out-Null
foreach ($template in $templates) {
    $text = [IO.File]::ReadAllText($template)
    foreach ($key in $tokens.Keys) { $text = $text.Replace("@@$key@@", $tokens[$key]) }
    if ($text -match '@@[A-Z0-9_]+@@') { throw "Unresolved token in $template" }
    $destination = Join-Path $OutputDirectory ([IO.Path]::GetFileNameWithoutExtension($template))
    [IO.File]::WriteAllText($destination, $text, [Text.UTF8Encoding]::new($false))
}
