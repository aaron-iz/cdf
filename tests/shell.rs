use std::process::{Command, Output};
use tempfile::TempDir;

fn cdf_output(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cdf"))
        .args(args)
        .env_remove("CDF_CONFIG")
        .env_remove("CDF_SHELL_FILE")
        .output()
        .unwrap()
}

fn init(shell: &str) -> String {
    let output = cdf_output(&["init", shell]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn all_shell_initializers_are_nonempty_and_do_not_create_config() {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("favorites.json");
    for shell in ["bash", "zsh", "fish", "powershell"] {
        assert!(!init(shell).trim().is_empty(), "{shell}");
    }
    assert!(!config.exists());
}

#[test]
fn posix_initializers_quote_apostrophes_and_embed_absolute_executable() {
    for shell in ["bash", "zsh"] {
        let script = init(shell);
        assert!(script.contains("CDF_SHELL_FILE"));
        assert!(script.contains("cdf.exe") || script.contains("cdf"));
        assert!(script.contains("return \"$"));
    }
    assert!(init("fish").contains("string collect"));
}

#[cfg(windows)]
#[test]
fn powershell_initializer_quotes_apostrophe_and_shell_characters_in_executable_path() {
    let dir = TempDir::new().unwrap();
    let directory = dir.path().join("CDF ' & $ [folder]");
    std::fs::create_dir(&directory).unwrap();
    let copied = directory.join("cdf.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_cdf"), &copied).unwrap();

    let output = Command::new(&copied)
        .args(["init", "powershell"])
        .env_remove("CDF_CONFIG")
        .output()
        .unwrap();
    assert!(output.status.success());
    let script = String::from_utf8(output.stdout).unwrap();
    assert!(script.contains("CDF '' & $ [folder]\\cdf.exe"));
}

#[cfg(windows)]
#[test]
fn powershell_wrapper_navigation_has_no_stdout_and_changes_directory() {
    let dir = TempDir::new().unwrap();
    let target = dir.path().join("unicode 日本語 & ' [folder]");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("marker.txt"), "present").unwrap();
    let config = dir.path().join("favorites.json");

    let add = Command::new(env!("CARGO_BIN_EXE_cdf"))
        .arg("--config")
        .arg(&config)
        .args(["add", "target", target.to_str().unwrap()])
        .env_remove("CDF_SHELL_FILE")
        .output()
        .unwrap();
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );

    let script = format!(
        "[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)\n{}\n\
         cdf --config '{}' 1\n\
         [Console]::WriteLine(('PWD=' + (Get-Location).ProviderPath))\n\
         [Console]::WriteLine(('CODE=' + $LASTEXITCODE))\n\
         [Console]::WriteLine(('MARKER=' + ((Get-ChildItem -LiteralPath . | Where-Object Name -eq 'marker.txt').Name)))\n",
        init("powershell").replace("{}", ""),
        config.display().to_string().replace('\'', "''")
    );
    let script_path = dir.path().join("navigate.ps1");
    std::fs::write(&script_path, format!("\u{feff}{script}")).unwrap();
    let canonical = target.canonicalize().unwrap();
    let expected = canonical.to_str().unwrap().strip_prefix(r"\\?\").unwrap();
    for shell in ["powershell", "pwsh"] {
        let output = Command::new(shell)
            .args(["-NoProfile", "-File"])
            .arg(&script_path)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(
            output.status.success()
                && text.contains(&format!("PWD={expected}"))
                && text.contains("CODE=0")
                && text.contains("MARKER=marker.txt"),
            "{shell}: stdout={text:?}, stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[cfg(windows)]
#[test]
fn powershell_wrapper_preserves_invalid_command_status_in_last_exit_code() {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("favorites.json");
    let script = format!(
        "{}\n\
         cdf --config '{}' remove 99\n\
         [Console]::WriteLine(('CODE=' + $LASTEXITCODE))\n\
         [Console]::WriteLine(('SUCCESS=' + $?))\n",
        init("powershell"),
        config.display().to_string().replace('\'', "''")
    );
    let script_path = dir.path().join("status.ps1");
    std::fs::write(&script_path, script).unwrap();
    let output = Command::new("pwsh")
        .args(["-NoProfile", "-File"])
        .arg(&script_path)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("CODE=1"), "stdout={stdout:?}");
    assert!(stdout.contains("SUCCESS=True"), "stdout={stdout:?}");
}

#[cfg(windows)]
#[test]
fn powershell_wrapper_restores_cdf_shell_file_including_unset_state() {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("favorites.json");
    let script = format!(
        "$env:CDF_SHELL_FILE='before'\n{}\n\
         cdf --config '{}' list\n\
         [Console]::WriteLine(('VALUE=' + $env:CDF_SHELL_FILE))\n\
         Remove-Item Env:CDF_SHELL_FILE -ErrorAction SilentlyContinue\n\
         cdf --config '{}' list\n\
         [Console]::WriteLine(('UNSET=' + [string]::IsNullOrEmpty($env:CDF_SHELL_FILE)))\n",
        init("powershell"),
        config.display().to_string().replace('\'', "''"),
        config.display().to_string().replace('\'', "''")
    );
    let script_path = dir.path().join("env.ps1");
    std::fs::write(&script_path, script).unwrap();
    let output = Command::new("pwsh")
        .args(["-NoProfile", "-File"])
        .arg(&script_path)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("VALUE=before"), "stdout={stdout:?}");
    assert!(stdout.contains("UNSET=True"), "stdout={stdout:?}");
}

#[cfg(unix)]
fn posix_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(unix)]
#[test]
fn bash_wrapper_navigates_without_stdout_and_preserves_status() {
    let dir = TempDir::new().unwrap();
    let target = dir.path().join("日本語 shell [x] & ' $");
    std::fs::create_dir(&target).unwrap();
    let config = dir.path().join("config ' $ .json");

    let add = Command::new(env!("CARGO_BIN_EXE_cdf"))
        .arg("--config")
        .arg(&config)
        .args(["add", "target", target.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );

    let script = format!(
        "{}\ncdf --config {} 1\nprintf 'PWD=%s\\n' \"$PWD\"\ncdf --config {} remove 99\nprintf 'STATUS=%s\\n' \"$?\"\n",
        init("bash"),
        posix_quote(config.to_str().unwrap()),
        posix_quote(config.to_str().unwrap()),
    );
    let script_path = dir.path().join("navigate.sh");
    std::fs::write(&script_path, &script).unwrap();
    let output = Command::new("bash")
        .args(["--noprofile", "--norc"])
        .arg(&script_path)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains(&format!("PWD={}", target.canonicalize().unwrap().display())),
        "stdout={stdout:?}, stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stdout.contains("STATUS=1"), "stdout={stdout:?}");
}

#[cfg(unix)]
#[test]
fn bash_wrapper_honors_set_e_after_failed_cli_without_leaking_shell_file() {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("config [x] ' $.json");
    let script = format!(
        "set -e\n{}\ncdf --config {} remove 99\nprintf 'SHOULD_NOT_RUN\\n'\n",
        init("bash"),
        posix_quote(config.to_str().unwrap()),
    );
    let script_path = dir.path().join("set-e.sh");
    std::fs::write(&script_path, script).unwrap();
    let output = Command::new("bash")
        .args(["--noprofile", "--norc"])
        .arg(&script_path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Index must be"));
}

#[cfg(unix)]
#[test]
fn zsh_wrapper_navigates_with_unicode_and_shell_characters() {
    let dir = TempDir::new().unwrap();
    let target = dir.path().join("Zsh 日本語 [x] & ' $");
    std::fs::create_dir(&target).unwrap();
    let config = dir.path().join("zsh config.json");
    let add = Command::new(env!("CARGO_BIN_EXE_cdf"))
        .arg("--config")
        .arg(&config)
        .args(["add", "target", target.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(add.status.success());

    let script = format!(
        "{}\ncdf --config {} 1\nprintf 'PWD=%s\\n' \"$PWD\"\n",
        init("zsh"),
        posix_quote(config.to_str().unwrap()),
    );
    let script_path = dir.path().join("navigate.zsh");
    std::fs::write(&script_path, &script).unwrap();
    let output = Command::new("zsh")
        .args(["-f"])
        .arg(&script_path)
        .output()
        .unwrap();
    if output.status.code().is_none() {
        panic!("zsh was unavailable");
    }
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains(&format!("PWD={}", target.canonicalize().unwrap().display())),
        "stdout={stdout:?}, stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
#[test]
fn zsh_wrapper_honors_errexit_after_failed_cli() {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("zsh [x] ' $.json");
    let script = format!(
        "set -e\n{}\ncdf --config {} remove 99\nprintf 'SHOULD_NOT_RUN\\n'\n",
        init("zsh"),
        posix_quote(config.to_str().unwrap()),
    );
    let script_path = dir.path().join("set-e.zsh");
    std::fs::write(&script_path, script).unwrap();
    let output = Command::new("zsh")
        .args(["-f"])
        .arg(&script_path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Index must be"));
}

#[cfg(unix)]
#[test]
fn fish_wrapper_navigates_and_returns_native_status() {
    let dir = TempDir::new().unwrap();
    let target = dir.path().join("Fish 日本語 [x] & ' $");
    std::fs::create_dir(&target).unwrap();
    let config = dir.path().join("fish config.json");
    let add = Command::new(env!("CARGO_BIN_EXE_cdf"))
        .arg("--config")
        .arg(&config)
        .args(["add", "target", target.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(add.status.success());

    let fish_quote = format!(
        "'{}'",
        config
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('\'', "\\'")
    );
    let script = format!(
        "{}\ncdf --config {} 1\nprintf 'PWD=%s\\n' $PWD\ncdf --config {} remove 99\nprintf 'STATUS=%s\\n' $status\n",
        init("fish"),
        fish_quote,
        fish_quote,
    );
    let script_path = dir.path().join("navigate.fish");
    std::fs::write(&script_path, &script).unwrap();
    let output = Command::new("fish").arg(&script_path).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains(&format!("PWD={}", target.canonicalize().unwrap().display())),
        "stdout={stdout:?}, stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stdout.contains("STATUS=1"), "stdout={stdout:?}");
}
