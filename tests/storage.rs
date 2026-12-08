use cdf::{Favorite, Store, move_item, reorder};
use tempfile::TempDir;

fn favorite(name: &str) -> Favorite {
    Favorite {
        name: name.into(),
        path: ".".into(),
    }
}

#[test]
fn stale_manager_cannot_overwrite_concurrent_cli_changes() {
    let dir = TempDir::new().unwrap();
    let store = Store {
        path: dir.path().join("favorites.json"),
    };
    let before = store.load().unwrap();
    store
        .update(|items| {
            items.push(favorite("new"));
            Ok(())
        })
        .unwrap();
    assert!(
        store
            .save_if_unchanged(&before, &[favorite("stale")])
            .is_err()
    );
    assert_eq!(store.load().unwrap(), vec![favorite("new")]);
}

#[test]
fn concurrent_writers_preserve_every_update() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("nested").join("favorites.json");
    let handles: Vec<_> = (0..20)
        .map(|i| {
            let path = path.clone();
            std::thread::spawn(move || {
                Store { path }
                    .update(|items| {
                        items.push(favorite(&format!("item-{i}")));
                        Ok(())
                    })
                    .unwrap();
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(Store { path }.load().unwrap().len(), 20);
}

#[test]
fn all_small_permutations_and_moves_match_expected_order() {
    for len in 1..=7 {
        let original: Vec<_> = (0..len).map(|i| favorite(&i.to_string())).collect();
        for from in 1..=len {
            for to in 1..=len {
                let mut items = original.clone();
                move_item(&mut items, from, to).unwrap();
                assert_eq!(items[to - 1], original[from - 1]);
                move_item(&mut items, to, from).unwrap();
                assert_eq!(items, original);
            }
        }
        let mut items = original.clone();
        let reverse: Vec<_> = (1..=len).rev().collect();
        reorder(&mut items, &reverse).unwrap();
        assert_eq!(items, original.into_iter().rev().collect::<Vec<_>>());
    }
}
