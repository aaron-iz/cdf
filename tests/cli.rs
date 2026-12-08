use std::process::{Command, Output};
use tempfile::TempDir;

fn run(home: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cdf"))
        .arg("--config")
        .arg(home.path().join("favorites.json"))
        .args(args)
        .env_remove("CDF_SHELL_FILE")
        .output()
        .unwrap()
}

fn ok(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn management_round_trip_with_one_based_indices() {
    let home = TempDir::new().unwrap();
    let path = home.path().to_str().unwrap();
    assert_eq!(ok(run(&home, &["list", "--json"])).trim(), "[]");
    ok(run(&home, &["add", "first", path]));
    ok(run(&home, &["add", "second", path, "--index", "1"]));
    let list = ok(run(&home, &["list", "--json"]));
    assert!(list.find("second").unwrap() < list.find("first").unwrap());
    ok(run(&home, &["edit", "2", "--name", "renamed"]));
    ok(run(&home, &["move", "2", "1"]));
    let list = ok(run(&home, &["list", "--json"]));
    assert!(list.find("renamed").unwrap() < list.find("second").unwrap());
    ok(run(&home, &["reorder", "2", "1"]));
    ok(run(&home, &["remove", "1"]));
    let list: serde_json::Value =
        serde_json::from_str(&ok(run(&home, &["list", "--json"]))).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["name"], "renamed");
    assert_eq!(ok(run(&home, &["path", "1"])), ok(run(&home, &["1"])));
}

#[test]
fn invalid_operations_leave_original_bytes_untouched() {
    let home = TempDir::new().unwrap();
    ok(run(&home, &["add", "first", home.path().to_str().unwrap()]));
    let file = home.path().join("favorites.json");
    let before = std::fs::read(&file).unwrap();
    for args in [
        vec!["remove", "0"],
        vec!["move", "1", "2"],
        vec!["reorder", "1", "1"],
        vec!["edit", "1"],
        vec!["add", " ", "."],
        vec!["add", "first", "."],
        vec!["add", "missing", "no-such-cdf-directory"],
    ] {
        assert!(!run(&home, &args).status.success(), "{args:?}");
        assert_eq!(std::fs::read(&file).unwrap(), before, "{args:?}");
    }
}

#[test]
fn legacy_bom_array_and_single_object_are_supported() {
    let home = TempDir::new().unwrap();
    let file = home.path().join("favorites.json");
    for json in [
        "\u{feff}[{\"name\":\"legacy\",\"path\":\"missing\"}]",
        "{\"name\":\"legacy\",\"path\":\"missing\"}",
    ] {
        std::fs::write(&file, json).unwrap();
        let list = ok(run(&home, &["list", "--json"]));
        assert!(list.contains("legacy"));
        assert!(!run(&home, &["path", "1"]).status.success());
    }
}

#[test]
fn malformed_data_is_never_silently_discarded() {
    let home = TempDir::new().unwrap();
    let file = home.path().join("favorites.json");
    for bytes in ["{broken", "null", "[{\"name\":\"missing path\"}]"] {
        std::fs::write(&file, bytes).unwrap();
        assert!(!run(&home, &["list"]).status.success());
        assert!(!run(&home, &["add", "test", "."]).status.success());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), bytes);
    }
}

#[test]
fn noninteractive_picker_and_manager_fail_fast() {
    let home = TempDir::new().unwrap();
    ok(run(&home, &["add", "test", "."]));
    for args in [vec![], vec!["--manage"], vec!["manage"]] {
        let out = run(&home, &args);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("terminal"));
    }
}

#[test]
fn shell_file_receives_only_successful_navigation() {
    let home = TempDir::new().unwrap();
    ok(run(&home, &["add", "test", "."]));
    let shell_file = home.path().join("shell-result");
    let output = Command::new(env!("CARGO_BIN_EXE_cdf"))
        .arg("--config")
        .arg(home.path().join("favorites.json"))
        .args(["path", "1"])
        .env("CDF_SHELL_FILE", &shell_file)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(std::path::Path::new(&std::fs::read_to_string(shell_file).unwrap()).is_dir());
}

#[test]
fn help_version_and_shell_initializers_need_no_config() {
    let home = TempDir::new().unwrap();
    for args in [
        vec!["--help"],
        vec!["--version"],
        vec!["init", "bash"],
        vec!["init", "zsh"],
        vec!["init", "fish"],
        vec!["init", "powershell"],
    ] {
        assert!(!ok(run(&home, &args)).is_empty());
    }
    assert!(!home.path().join("favorites.json").exists());
}
