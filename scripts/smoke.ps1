#requires -Version 7.0
[CmdletBinding()]
param([Parameter(Mandatory)][string]$BinaryPath)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$binary = (Resolve-Path -LiteralPath $BinaryPath).ProviderPath
$version = & $binary --version
if ($LASTEXITCODE -ne 0 -or "$version".Trim() -cne 'cdf 2.0.0') {
    throw "Unexpected binary version: $version"
}
foreach ($shell in @('powershell', 'bash', 'zsh', 'fish')) {
    $integration = & $binary init $shell
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace(($integration -join "`n"))) {
        throw "cdf init $shell failed or returned empty integration."
    }
}
Write-Output 'Verified cdf 2.0.0 and nonempty integration for powershell/bash/zsh/fish.'
