#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][string]$ChecksumFile,
    [string]$InstallDirectory = (Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs\cdf\bin'),
    [switch]$Force
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Assert-SafeDirectory([string]$Path) {
    if (-not [IO.Path]::IsPathFullyQualified($Path)) { throw 'InstallDirectory must be absolute.' }
    $full = [IO.Path]::GetFullPath($Path)
    if ($full.TrimEnd('\', '/') -eq [IO.Path]::GetPathRoot($full).TrimEnd('\', '/')) {
        throw 'Installing into a filesystem root is not allowed.'
    }
    $cursor = $full
    while ($cursor) {
        if (Test-Path -LiteralPath $cursor) {
            $item = Get-Item -LiteralPath $cursor -Force
            if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw "Install path contains a non-directory or link: $cursor"
            }
        } elseif ($null -ne (Get-Item -LiteralPath $cursor -Force -ErrorAction SilentlyContinue)) {
            throw "Install path contains a dangling link: $cursor"
        }
        $cursor = [IO.Path]::GetDirectoryName($cursor)
    }
    return $full
}

$archivePath = (Resolve-Path -LiteralPath $Archive).ProviderPath
$name = [IO.Path]::GetFileName($archivePath)
$matching = @(Get-Content -LiteralPath $ChecksumFile | Where-Object {
    $_ -cmatch ('^[a-fA-F0-9]{64}  ' + [regex]::Escape($name) + '$')
})
if ($matching.Count -ne 1) { throw 'Checksum file must contain exactly one SHA256 entry for this archive.' }
$expected = $matching[0].Substring(0, 64)
if ((Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash -ine $expected) {
    throw 'Archive SHA256 mismatch.'
}
Add-Type -AssemblyName System.IO.Compression
$zip = [IO.Compression.ZipFile]::OpenRead($archivePath)
$temporary = $null
try {
    if ($zip.Entries.Count -ne 1 -or $zip.Entries[0].FullName -cne 'cdf.exe') {
        throw 'Archive must contain only cdf.exe at its root.'
    }
    $entry = $zip.Entries[0]
    $unixType = ($entry.ExternalAttributes -shr 16) -band 0xF000
    if ($unixType -ne 0 -and $unixType -ne 0x8000) { throw 'Archive payload must be a regular file.' }
    if ($entry.Length -eq 0) { throw 'Archive payload is empty.' }
    $destination = Assert-SafeDirectory $InstallDirectory
    $binary = Join-Path $destination 'cdf.exe'
    $existing = Get-Item -LiteralPath $binary -Force -ErrorAction SilentlyContinue
    if ($existing) {
        if ($existing.PSIsContainer -or ($existing.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Refusing to replace a directory or link.'
        }
        if (-not $Force) { throw 'cdf.exe already exists; use -Force to replace it.' }
    }
    [IO.Directory]::CreateDirectory($destination) | Out-Null
    $temporary = Join-Path $destination ('.cdf-' + [Guid]::NewGuid().ToString('N'))
    $inputStream = $entry.Open()
    try {
        $outputStream = [IO.File]::Open($temporary, [IO.FileMode]::CreateNew)
        try { $inputStream.CopyTo($outputStream) } finally { $outputStream.Dispose() }
    } finally { $inputStream.Dispose() }
    Move-Item -LiteralPath $temporary -Destination $binary -Force:$Force
    Write-Output "Installed: $binary"
    $quotedBinary = $binary.Replace("'", "''")
    Write-Output 'No PATH or profile changes were made; shell wrappers embed the installed executable path.'
    Write-Output "Review integration: & '$quotedBinary' init powershell"
    Write-Output "Load after review: & '$quotedBinary' init powershell | Out-String | Invoke-Expression"
} finally {
    $zip.Dispose()
    if ($temporary -and (Test-Path -LiteralPath $temporary)) {
        Remove-Item -LiteralPath $temporary -Force
    }
}
