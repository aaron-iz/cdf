# Forward all arguments to the offline native-binary installer.
$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot 'scripts\install.ps1') @args
