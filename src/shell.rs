use anyhow::{Result, bail};

pub fn init(shell: &str) -> Result<String> {
    // Embed the resolved executable, so wrappers work without PATH changes.
    let exe = std::env::current_exe()?;
    let exe = exe
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("Executable path is not UTF-8"))?;
    let posix = format!("'{}'", exe.replace('\'', "'\\''"));
    Ok(match shell {
        "bash" | "zsh" => format!(
            r#"cdf() {{
    local _cdf_file _cdf_status _cdf_path
    _cdf_file=$(mktemp) || return
    CDF_SHELL_FILE="$_cdf_file" {posix} "$@"
    _cdf_status=$?
    if [ "$_cdf_status" -eq 0 ] && [ -s "$_cdf_file" ]; then
        _cdf_path=$(cat -- "$_cdf_file")
        cd -- "$_cdf_path" || _cdf_status=$?
    fi
    rm -f -- "$_cdf_file"
    return "$_cdf_status"
}}
"#
        ),
        "fish" => {
            let fish = format!("'{}'", exe.replace('\\', "\\\\").replace('\'', "\\'"));
            format!(
                r#"function cdf
    set -l _cdf_file (mktemp)
    or return
    env CDF_SHELL_FILE="$_cdf_file" {fish} $argv
    set -l _cdf_status $status
    if test $_cdf_status -eq 0; and test -s "$_cdf_file"
        set -l _cdf_path (string collect < "$_cdf_file")
        cd -- "$_cdf_path"
        or set _cdf_status $status
    end
    rm -f -- "$_cdf_file"
    return $_cdf_status
end
"#
            )
        }
        "powershell" => {
            let ps = exe.replace('\'', "''");
            format!(
                r#"function global:cdf {{
    $cdfFile = [IO.Path]::GetTempFileName()
    $cdfOld = $env:CDF_SHELL_FILE
    try {{
        $env:CDF_SHELL_FILE = $cdfFile
        & '{ps}' @args
        $cdfStatus = $LASTEXITCODE
        if ($cdfStatus -eq 0 -and (Get-Item -LiteralPath $cdfFile).Length -gt 0) {{
            $cdfPath = [IO.File]::ReadAllText($cdfFile)
            # Keep PowerShell in its ordinary filesystem namespace, not Windows verbatim paths.
            if ($cdfPath.StartsWith('\\?\UNC\', [StringComparison]::OrdinalIgnoreCase)) {{
                $cdfPath = '\\' + $cdfPath.Substring(8)
            }} elseif ($cdfPath -match '^\\\\\?\\[A-Za-z]:\\') {{
                $cdfPath = $cdfPath.Substring(4)
            }}
            Set-Location -LiteralPath $cdfPath -ErrorAction Stop
        }}
        $global:LASTEXITCODE = $cdfStatus
    }} finally {{
        $env:CDF_SHELL_FILE = $cdfOld
        Remove-Item -LiteralPath $cdfFile -Force -ErrorAction SilentlyContinue
    }}
}}
"#
            )
        }
        _ => bail!("Unsupported shell: {shell}"),
    })
}
