#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$BinaryPath,
    [Parameter(Mandatory)]
    [ValidateSet('x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc',
        'x86_64-apple-darwin', 'aarch64-apple-darwin',
        'x86_64-unknown-linux-musl', 'aarch64-unknown-linux-musl')]
    [string]$Target,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [ValidateSet('2.0.0')][string]$Version = '2.0.0'
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$binary = Get-Item -LiteralPath $BinaryPath -Force
if ($binary.PSIsContainer -or ($binary.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'BinaryPath must be a regular file.'
}
$output = [IO.Path]::GetFullPath($OutputDirectory)
[IO.Directory]::CreateDirectory($output) | Out-Null
$windows = $Target.Contains('windows')
$extension = if ($windows) { 'zip' } else { 'tar.gz' }
$name = "cdf-$Version-$Target.$extension"
$archive = Join-Path $output $name
if (Test-Path -LiteralPath $archive) { throw "Output already exists: $archive" }
$staging = Join-Path $output ('.stage-' + [Guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($staging) | Out-Null
try {
    $payload = if ($windows) { 'cdf.exe' } else { 'cdf' }
    Copy-Item -LiteralPath $binary.FullName -Destination (Join-Path $staging $payload)
    if ($windows) {
        Add-Type -AssemblyName System.IO.Compression
        $zip = [IO.Compression.ZipFile]::Open($archive, [IO.Compression.ZipArchiveMode]::Create)
        try {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $zip, (Join-Path $staging $payload), $payload) | Out-Null
        } finally { $zip.Dispose() }
    } else {
        if (-not $IsWindows) {
            & chmod 755 (Join-Path $staging $payload)
            if ($LASTEXITCODE -ne 0) { throw 'chmod failed.' }
        }
        & tar -czf $archive -C $staging $payload
        if ($LASTEXITCODE -ne 0) { throw 'tar failed.' }
    }
    $hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$archive.sha256", "$hash  $name`n", [Text.UTF8Encoding]::new($false))
    Write-Output $archive
} finally {
    Remove-Item -LiteralPath $staging -Recurse -Force
}
