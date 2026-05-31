# cdf installer
param([switch]$Uninstall)

$ErrorActionPreference = "Stop"

$cdfDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$marker = "# cdf - cd to favorites"

# ---- Uninstall ----------------------------------------------------------
if ($Uninstall) {
    if (Test-Path $PROFILE) {
        $lines  = Get-Content $PROFILE
        $start  = ($lines | Select-String -SimpleMatch $marker).LineNumber - 1
        if ($start -ge 0) {
            # Remove the cdf block (marker line + the function block that follows)
            $end = $start
            $braces = 0
            for ($i = $start; $i -lt $lines.Count; $i++) {
                if ($lines[$i] -match '\{') { $braces++ }
                if ($lines[$i] -match '\}') { $braces-- }
                $end = $i
                if ($i -gt $start -and $braces -eq 0) { break }
            }
            $newLines = @($lines[0..($start-1)]) + @($lines[($end+1)..($lines.Count-1)])
            $newLines | Set-Content $PROFILE -Encoding UTF8
            Write-Host "cdf removed from profile." -ForegroundColor Yellow
        } else {
            Write-Host "cdf not found in profile." -ForegroundColor Yellow
        }
    }
    Write-Host "Uninstall complete. AppData\cdf folder was left intact." -ForegroundColor Cyan
    exit 0
}

# ---- Check Node.js ------------------------------------------------------
if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
    Write-Host "ERROR: Node.js is not installed. Download it from https://nodejs.org" -ForegroundColor Red
    exit 1
}
$nodeVer = node --version
Write-Host "Node.js $nodeVer found." -ForegroundColor Green

# ---- npm install --------------------------------------------------------
Write-Host "Installing dependencies..."
Push-Location $cdfDir
npm install --silent
Pop-Location
Write-Host "Dependencies installed." -ForegroundColor Green

# ---- Inject into PowerShell profile ------------------------------------
$profileDir = Split-Path $PROFILE
if (-not (Test-Path $profileDir)) {
    New-Item -ItemType Directory -Force $profileDir | Out-Null
}
if (-not (Test-Path $PROFILE)) {
    New-Item -ItemType File -Force $PROFILE | Out-Null
}

$existing = Get-Content $PROFILE -Raw -ErrorAction SilentlyContinue
if ($existing -match [regex]::Escape($marker)) {
    Write-Host "cdf is already in your profile." -ForegroundColor Yellow
} else {
    $block = @"


$marker
function cdf {
    `$cdfScript = "$cdfDir\index.js"
    if (`$args.Count -gt 0) {
        node `$cdfScript `$args
    } else {
        `$path = node `$cdfScript
        if (`$LASTEXITCODE -eq 0 -and `$path) {
            Set-Location `$path.Trim()
        }
    }
}
"@
    Add-Content $PROFILE -Value $block -Encoding UTF8
    Write-Host "cdf added to: $PROFILE" -ForegroundColor Green
}

# ---- Create AppData dir -------------------------------------------------
$appDataDir = Join-Path $env:APPDATA "cdf"
if (-not (Test-Path $appDataDir)) {
    New-Item -ItemType Directory -Force $appDataDir | Out-Null
}

Write-Host ""
Write-Host "Done! Restart your terminal (or run '. `$PROFILE') and use:" -ForegroundColor Cyan
Write-Host "  cdf           - pick a favorite and cd to it"
Write-Host "  cdf --manage  - open the GUI to add/remove/reorder favorites"
