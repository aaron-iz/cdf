use cdf::{
    Favorite, Store, add, edit, index, move_item, reorder, selected_path, validated_favorite,
};
use std::process::Command;
use tempfile::TempDir;

fn favorite(name: &str) -> Favorite {
    Favorite {
        name: name.into(),
        path: ".".into(),
    }
}

#[test]
fn every_permutation_up_to_seven_items_preserves_identity() {
    fn permutations(prefix: &mut Vec<usize>, remaining: &mut Vec<usize>, original: &[Favorite]) {
        if remaining.is_empty() {
            let mut items = original.to_vec();
            reorder(&mut items, prefix).unwrap();
            let expected: Vec<_> = prefix.iter().map(|&i| original[i - 1].clone()).collect();
            assert_eq!(items, expected);
            return;
        }
        for i in 0..remaining.len() {
            let value = remaining.remove(i);
            prefix.push(value);
            permutations(prefix, remaining, original);
            prefix.pop();
            remaining.insert(i, value);
        }
    }
    for len in 0..=7 {
        let original: Vec<_> = (0..len).map(|i| favorite(&i.to_string())).collect();
        permutations(&mut vec![], &mut (1..=len).collect(), &original);
    }
}

#[test]
fn every_invalid_index_leaves_the_model_unchanged() {
    for len in 0..=8 {
        let original: Vec<_> = (0..len).map(|i| favorite(&i.to_string())).collect();
        for invalid in [0, len + 1, usize::MAX] {
            assert!(index(invalid, len).is_err());
            let mut items = original.clone();
            assert!(move_item(&mut items, invalid, 1).is_err());
            assert_eq!(items, original);
            assert!(move_item(&mut items, 1, invalid).is_err());
            assert_eq!(items, original);
            assert!(edit(&mut items, invalid, favorite("replacement")).is_err());
            assert_eq!(items, original);
        }
    }
}

#[test]
fn failed_edit_duplicate_or_invalid_insert_is_transactional() {
    let original = vec![favorite("one"), favorite("two")];
    let mut items = original.clone();
    assert!(edit(&mut items, 1, favorite("two")).is_err());
    assert_eq!(items, original);
    assert!(add(&mut items, favorite("one"), None).is_err());
    assert_eq!(items, original);
    assert!(add(&mut items, favorite("new"), Some(0)).is_err());
    assert_eq!(items, original);
    assert!(reorder(&mut items, &[2, 2]).is_err());
    assert_eq!(items, original);
}

#[test]
fn validation_handles_unicode_relative_paths_and_control_characters() {
    let home = TempDir::new().unwrap();
    let directory = home.path().join("日本語 with 'quotes' & $symbols");
    std::fs::create_dir(&directory).unwrap();
    let favorite = validated_favorite("  日本語 🚀  ", directory.to_str().unwrap()).unwrap();
    assert_eq!(favorite.name, "日本語 🚀");
    assert!(std::path::Path::new(&favorite.path).is_absolute());
    assert!(selected_path(&[favorite], 1).is_ok());
    for name in ["", " ", "line\nbreak", "escape\u{1b}", "nul\0"] {
        assert!(validated_favorite(name, ".").is_err());
    }
    assert!(validated_favorite("file", file!()).is_err());
    assert!(validated_favorite("empty path", "").is_err());
}

#[test]
fn absent_reads_do_not_create_files_and_failed_updates_preserve_data() {
    let home = TempDir::new().unwrap();
    let store = Store {
        path: home.path().join("nested").join("favorites.json"),
    };
    assert!(store.load().unwrap().is_empty());
    assert!(!store.path.parent().unwrap().exists());
    store
        .update(|items| add(items, favorite("saved"), None))
        .unwrap();
    let before = std::fs::read(&store.path).unwrap();
    let result = store.update(|items| {
        items.clear();
        anyhow::bail!("simulate failed mutation")
    });
    assert!(result.is_err());
    assert_eq!(std::fs::read(&store.path).unwrap(), before);
    let leftovers = std::fs::read_dir(store.path.parent().unwrap())
        .unwrap()
        .count();
    assert_eq!(
        leftovers, 2,
        "only favorites and its stable lock should remain"
    );
}

#[test]
fn explicit_config_overrides_environment_and_global_flags_work_after_subcommands() {
    let home = TempDir::new().unwrap();
    let explicit = home.path().join("explicit.json");
    let environment = home.path().join("environment.json");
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
        .args(["add", "environment", "."])
        .env("CDF_CONFIG", &environment)
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(environment.exists());
}

#[test]
fn mutually_exclusive_navigation_modes_fail_without_mutation() {
    let home = TempDir::new().unwrap();
    for args in [
        vec!["--manage", "list"],
        vec!["1", "list"],
        vec!["--manage", "1"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_cdf"))
            .arg("--config")
            .arg(home.path().join("favorites.json"))
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
}
