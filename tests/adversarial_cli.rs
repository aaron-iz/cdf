use std::process::{Command, Output};
use tempfile::TempDir;

fn cdf(config: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cdf"))
        .arg("--config")
        .arg(config)
        .args(args)
        .env_remove("CDF_SHELL_FILE")
        .env_remove("CDF_CONFIG")
        .output()
        .unwrap()
}

fn success(output: &Output) -> String {
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn unicode_spaces_and_literal_shell_characters_survive_round_trip() {
    let dir = TempDir::new().unwrap();
    let directory = dir.path().join("日本語 folder [x] & 'apostrophe' $dollar");
    std::fs::create_dir(&directory).unwrap();
    let config = dir.path().join("配置 file.json");

    assert!(
        cdf(
            &config,
            &[
                "add",
                "星 🚀 [one] & $ ; \"quotes\"",
                directory.to_str().unwrap()
            ]
        )
        .status
        .success()
    );
    let json = success(&cdf(&config, &["list", "--json"]));
    assert!(json.contains("星 🚀 [one] & $ ; \\\"quotes\\\""));
    assert!(json.contains("日本語 folder [x] & 'apostrophe' $dollar"));
    assert_eq!(
        success(&cdf(&config, &["path", "1"])).trim(),
        directory.canonicalize().unwrap().to_string_lossy()
    );
}

#[test]
fn config_environment_precedence_and_global_position_hold() {
    let dir = TempDir::new().unwrap();
    let explicit = dir.path().join("explicit config.json");
    let environment = dir.path().join("environment.json");

    let out = Command::new(env!("CARGO_BIN_EXE_cdf"))
        .args(["add", "explicit", ".", "--config"])
        .arg(&explicit)
        .env("CDF_CONFIG", &environment)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(explicit.exists());
    assert!(!environment.exists());

    let out = Command::new(env!("CARGO_BIN_EXE_cdf"))
        .args(["list", "--json", "--config"])
        .arg(&explicit)
        .env_remove("CDF_CONFIG")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains("explicit"));
}

#[test]
fn shell_file_is_written_only_for_successful_navigation() {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("favorites.json");
    assert!(
        cdf(&config, &["add", "test", dir.path().to_str().unwrap()])
            .status
            .success()
    );
    let shell_file = dir.path().join("navigation result");

    let success = Command::new(env!("CARGO_BIN_EXE_cdf"))
        .args(["--config"])
        .arg(&config)
        .args(["path", "1"])
        .env("CDF_SHELL_FILE", &shell_file)
        .output()
        .unwrap();
    assert!(success.status.success());
    assert!(success.stdout.is_empty());
    assert_eq!(
        std::fs::read_to_string(&shell_file).unwrap(),
        dir.path().canonicalize().unwrap().to_string_lossy()
    );

    std::fs::write(&shell_file, "sentinel").unwrap();
    let failure = Command::new(env!("CARGO_BIN_EXE_cdf"))
        .args(["--config"])
        .arg(&config)
        .args(["path", "99"])
        .env("CDF_SHELL_FILE", &shell_file)
        .output()
        .unwrap();
    assert!(!failure.status.success());
    assert!(failure.stdout.is_empty());
    assert_eq!(std::fs::read_to_string(&shell_file).unwrap(), "sentinel");
}

#[test]
fn control_characters_are_rejected_and_failed_mutations_are_atomic() {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("favorites.json");
    assert!(
        cdf(&config, &["add", "one", dir.path().to_str().unwrap()])
            .status
            .success()
    );
    let before = std::fs::read(&config).unwrap();

    for args in [
        vec!["add", "line\nbreak", dir.path().to_str().unwrap()],
        vec!["add", "escape\u{1b}", dir.path().to_str().unwrap()],
        vec!["edit", "1", "--name", ""],
        vec!["remove", "0"],
        vec!["move", "1", "2"],
        vec!["reorder", "1", "1"],
    ] {
        let out = cdf(&config, &args);
        assert!(!out.status.success(), "{args:?}");
        assert_eq!(std::fs::read(&config).unwrap(), before, "{args:?}");
    }
}

#[test]
fn malformed_json_bom_single_object_and_missing_directory_do_not_reset() {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("favorites.json");
    for bytes in [
        "{broken",
        "null",
        "[{\"name\":\"missing path\"}]",
        "\u{feff}{broken",
    ] {
        std::fs::write(&config, bytes).unwrap();
        assert!(!cdf(&config, &["list"]).status.success());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), bytes);
    }

    std::fs::write(
        &config,
        "{\"name\":\"legacy\",\"path\":\"C:\\\\definitely\\\\missing\\\\cdf\"}",
    )
    .unwrap();
    assert!(cdf(&config, &["list", "--json"]).status.success());
    assert!(!cdf(&config, &["path", "1"]).status.success());
}

#[test]
fn reorder_move_and_duplicate_name_boundaries_are_transactional() {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("favorites.json");
    for name in ["a", "b", "c"] {
        assert!(
            cdf(&config, &["add", name, dir.path().to_str().unwrap()])
                .status
                .success()
        );
    }
    let before = std::fs::read(&config).unwrap();
    for args in [
        vec!["reorder", "1", "1", "3"],
        vec!["reorder", "1", "2"],
        vec!["move", "1", "4"],
        vec!["add", "a", "."],
        vec!["edit", "1", "--name", "b"],
        vec!["remove", "0"],
    ] {
        assert!(!cdf(&config, &args).status.success(), "{args:?}");
        assert_eq!(std::fs::read(&config).unwrap(), before, "{args:?}");
    }
}

#[test]
fn concurrent_cli_updates_preserve_every_insert() {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("nested").join("favorites.json");
    let handles: Vec<_> = (0..12)
        .map(|i| {
            let config = config.clone();
            let name = format!("item-{i}");
            let path = dir.path().to_string_lossy().into_owned();
            std::thread::spawn(move || {
                let out = Command::new(env!("CARGO_BIN_EXE_cdf"))
                    .arg("--config")
                    .arg(&config)
                    .args(["add", &name, &path])
                    .env_remove("CDF_SHELL_FILE")
                    .env_remove("CDF_CONFIG")
                    .output()
                    .unwrap();
                assert!(
                    out.status.success(),
                    "{}",
                    String::from_utf8_lossy(&out.stderr)
                );
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    let json = success(&cdf(&config, &["list", "--json"]));
    let values: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(values.as_array().unwrap().len(), 12);
}
