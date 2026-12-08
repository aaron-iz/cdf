use cdf::{
    Favorite,
    ui::{Action, App, Mode},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

fn items() -> Vec<Favorite> {
    ["Alpha", "Beta", "Gamma"]
        .into_iter()
        .map(|name| Favorite {
            name: name.into(),
            path: std::env::current_dir().unwrap().to_string_lossy().into(),
        })
        .collect()
}

fn key(app: &mut App, code: KeyCode) -> Action {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

#[test]
fn filtering_keeps_original_indices_for_navigation() {
    let mut app = App::new(items(), false);
    key(&mut app, KeyCode::Char('/'));
    for c in "beta".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.filtered(), vec![1]);
    assert_eq!(key(&mut app, KeyCode::Enter), Action::Choose(2));
}

#[test]
fn manager_reorder_delete_and_discard_confirmation() {
    let mut app = App::new(items(), true);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Char('K'));
    assert_eq!(app.items[0].name, "Beta");
    assert!(app.dirty());
    key(&mut app, KeyCode::Char('d'));
    assert_eq!(app.items.len(), 3);
    key(&mut app, KeyCode::Char('y'));
    assert_eq!(app.items.len(), 2);
    key(&mut app, KeyCode::Char('q'));
    assert!(matches!(app.mode, Mode::Discard));
    assert_eq!(key(&mut app, KeyCode::Char('n')), Action::Continue);
    assert_eq!(key(&mut app, KeyCode::Char('s')), Action::Save);
}

#[test]
fn editing_validates_and_escape_discards_form() {
    let mut app = App::new(items(), true);
    key(&mut app, KeyCode::Char('a'));
    key(&mut app, KeyCode::Enter);
    assert!(!app.message.is_empty());
    assert_eq!(app.items.len(), 3);
    key(&mut app, KeyCode::Esc);
    assert!(!app.dirty());
}

#[test]
fn move_to_index_works_and_rejects_zero_without_mutation() {
    let mut app = App::new(items(), true);
    key(&mut app, KeyCode::Char('m'));
    key(&mut app, KeyCode::Char('0'));
    key(&mut app, KeyCode::Enter);
    assert!(!app.dirty());
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('m'));
    key(&mut app, KeyCode::Char('3'));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.items[2].name, "Alpha");
}

#[test]
fn renders_empty_unicode_filtered_and_tiny_terminals_without_panics() {
    for (width, height) in [(1, 1), (12, 4), (80, 24), (160, 50)] {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        for data in [
            vec![],
            items(),
            vec![Favorite {
                name: "日本語 🚀".into(),
                path: ".".into(),
            }],
        ] {
            let mut app = App::new(data, true);
            terminal.draw(|frame| app.draw(frame)).unwrap();
            key(&mut app, KeyCode::Char('a'));
            terminal.draw(|frame| app.draw(frame)).unwrap();
            key(&mut app, KeyCode::Esc);
            key(&mut app, KeyCode::Char('/'));
            key(&mut app, KeyCode::Char('z'));
            terminal.draw(|frame| app.draw(frame)).unwrap();
        }
    }
}

#[test]
fn offline_favorites_can_be_renamed_in_manager_just_like_cli() {
    let mut app = App::new(
        vec![Favorite {
            name: "Old".into(),
            path: "cdf-directory-that-does-not-exist".into(),
        }],
        true,
    );
    key(&mut app, KeyCode::Char('e'));
    app.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    for c in "Renamed".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.items[0].name, "Renamed");
    assert_eq!(app.items[0].path, "cdf-directory-that-does-not-exist");
}
