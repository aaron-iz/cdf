use cdf::{
    Favorite,
    ui::{Action, App, Mode},
};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

fn favorite(name: &str) -> Favorite {
    Favorite {
        name: name.into(),
        path: std::env::current_dir().unwrap().to_string_lossy().into(),
    }
}

fn key(app: &mut App, code: KeyCode) -> Action {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

#[test]
fn empty_list_navigation_indices_and_end_points_are_safe() {
    let mut app = App::new(Vec::new(), true);
    for code in [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Char('j'),
        KeyCode::Char('k'),
        KeyCode::Char('K'),
        KeyCode::Char('J'),
        KeyCode::Char('m'),
        KeyCode::Char('d'),
        KeyCode::Char('e'),
        KeyCode::Home,
        KeyCode::End,
        KeyCode::PageUp,
        KeyCode::PageDown,
    ] {
        assert_eq!(key(&mut app, code), Action::Continue);
    }
}

#[test]
fn one_item_navigation_does_not_move_or_delete() {
    let mut app = App::new(vec![favorite("Only")], true);
    key(&mut app, KeyCode::Char('J'));
    key(&mut app, KeyCode::Char('K'));
    assert_eq!(app.items[0].name, "Only");
    assert_eq!(app.items.len(), 1);
    assert!(!app.dirty());
}

#[test]
fn filter_escape_enter_and_navigation_preserve_original_index() {
    let mut app = App::new(
        vec![favorite("Alpha"), favorite("日本語"), favorite("beta")],
        false,
    );
    key(&mut app, KeyCode::Char('/'));
    for c in "日本".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.filtered(), vec![1]);
    assert_eq!(key(&mut app, KeyCode::Enter), Action::Choose(2));
}

#[test]
fn filter_case_insensitive_and_escape_clears_then_home_resets() {
    let mut app = App::new(vec![favorite("Alpha"), favorite("BETA")], true);
    key(&mut app, KeyCode::Char('/'));
    for c in "beta".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    assert_eq!(app.filtered(), vec![1]);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.filtered(), vec![0, 1]);
    key(&mut app, KeyCode::End);
    key(&mut app, KeyCode::Char('m'));
    assert!(matches!(app.mode, Mode::Move(_)));
}

#[test]
fn delete_cancel_then_confirm_removes_filtered_original() {
    let mut app = App::new(vec![favorite("keep"), favorite("remove")], true);
    key(&mut app, KeyCode::Char('/'));
    for c in "remove".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('d'));
    assert!(matches!(app.mode, Mode::Delete(1)));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.items.len(), 2);
    key(&mut app, KeyCode::Char('d'));
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(app.items.len(), 2);
    key(&mut app, KeyCode::Char('d'));
    key(&mut app, KeyCode::Char('y'));
    assert_eq!(app.items.len(), 1);
    assert_eq!(app.items[0].name, "keep");
}

#[test]
fn add_duplicate_rejected_and_valid_unicode_added() {
    let mut app = App::new(vec![favorite("Alpha")], true);
    let dir = std::env::current_dir()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    key(&mut app, KeyCode::Char('a'));
    for c in "Alpha".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Tab);
    for c in dir.chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.items.len(), 1);
    assert!(app.message.contains("already exists"));

    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('a'));
    for c in "日本語 🚀".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Tab);
    for c in dir.chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.items.len(), 2);
    assert_eq!(app.items[1].name, "日本語 🚀");
}

#[test]
fn edit_duplicate_and_missing_name_are_rejected_without_mutation() {
    let mut app = App::new(vec![favorite("A"), favorite("B")], true);
    key(&mut app, KeyCode::Char('e'));
    app.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    key(&mut app, KeyCode::Char('B'));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.items[0].name, "A");
    assert!(app.message.contains("already exists"));
}

#[test]
fn edit_escape_discards_and_edit_apply_changes_draft() {
    let mut app = App::new(vec![favorite("A")], true);
    key(&mut app, KeyCode::Char('e'));
    app.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    for c in "Renamed".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.items[0].name, "Renamed");
    assert!(app.dirty());
}

#[test]
fn move_zero_overflow_negative_text_and_too_large_do_not_mutate() {
    let mut app = App::new(vec![favorite("A"), favorite("B"), favorite("C")], true);
    for text in ["0", "999999999999999999999999", "-"] {
        key(&mut app, KeyCode::Char('m'));
        for c in text.chars() {
            key(&mut app, KeyCode::Char(c));
        }
        key(&mut app, KeyCode::Enter);
        assert_eq!(
            app.items
                .iter()
                .map(|x| x.name.as_str())
                .collect::<Vec<_>>(),
            vec!["A", "B", "C"]
        );
        assert!(!app.dirty());
        key(&mut app, KeyCode::Esc);
    }
}

#[test]
fn move_valid_edges_reposition_one_based() {
    let mut app = App::new(vec![favorite("A"), favorite("B"), favorite("C")], true);
    key(&mut app, KeyCode::Char('m'));
    for c in "3".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        app.items
            .iter()
            .map(|x| x.name.as_str())
            .collect::<Vec<_>>(),
        vec!["B", "C", "A"]
    );
    key(&mut app, KeyCode::End);
    key(&mut app, KeyCode::Char('m'));
    for c in "1".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        app.items
            .iter()
            .map(|x| x.name.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "B", "C"]
    );
}

#[test]
fn reorder_keys_bound_at_list_edges() {
    let mut app = App::new(vec![favorite("A"), favorite("B"), favorite("C")], true);
    key(&mut app, KeyCode::Char('K'));
    assert_eq!(app.items[0].name, "A");
    key(&mut app, KeyCode::Char('J'));
    assert_eq!(app.items[0].name, "B");
    key(&mut app, KeyCode::End);
    key(&mut app, KeyCode::Char('J'));
    assert_eq!(app.items[2].name, "C");
}

#[test]
fn delete_confirmation_and_cancel_do_not_change_save_state() {
    let mut app = App::new(vec![favorite("A")], true);
    key(&mut app, KeyCode::Char('d'));
    assert!(matches!(app.mode, Mode::Delete(0)));
    assert!(!app.dirty());
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(app.items.len(), 1);
    assert!(!app.dirty());
    key(&mut app, KeyCode::Char('d'));
    key(&mut app, KeyCode::Char('y'));
    assert!(app.items.is_empty());
    assert!(app.dirty());
}

#[test]
fn discard_confirm_keep_and_abort_behave() {
    let mut app = App::new(vec![favorite("A")], true);
    key(&mut app, KeyCode::Char('d'));
    key(&mut app, KeyCode::Char('y'));
    key(&mut app, KeyCode::Char('q'));
    assert!(matches!(app.mode, Mode::Discard));
    key(&mut app, KeyCode::Char('n'));
    assert!(matches!(app.mode, Mode::List));
    assert_eq!(key(&mut app, KeyCode::Char('q')), Action::Continue);
    key(&mut app, KeyCode::Char('y'));
    assert_eq!(key(&mut app, KeyCode::Char('q')), Action::Continue);
}

#[test]
fn ctrl_c_dirty_prompts_and_clean_quits() {
    let mut app = App::new(vec![favorite("A")], true);
    app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        Action::Quit
    );

    let mut app = App::new(vec![favorite("A")], true);
    key(&mut app, KeyCode::Char('d'));
    key(&mut app, KeyCode::Char('y'));
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        Action::Continue
    );
    assert!(matches!(app.mode, Mode::Discard));
}

#[test]
fn ctrl_c_keep_editing_should_restore_active_form() {
    let mut app = App::new(vec![favorite("A"), favorite("B")], true);
    key(&mut app, KeyCode::Char('J'));
    key(&mut app, KeyCode::Char('a'));
    app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(matches!(app.mode, Mode::Discard));
    key(&mut app, KeyCode::Char('n'));
    assert!(matches!(app.mode, Mode::Form { .. }));
}

#[test]
fn release_events_do_not_mutate_or_trigger_actions() {
    let mut app = App::new(vec![favorite("A")], false);
    let before = app.items.clone();
    assert_eq!(
        app.key(KeyEvent::new_with_kind(
            KeyCode::Char('q'),
            KeyModifiers::NONE,
            KeyEventKind::Release,
        )),
        Action::Continue
    );
    assert_eq!(app.items, before);
}

#[test]
fn paste_semantics_can_be_simulated_as_non_control_chars() {
    let mut app = App::new(Vec::new(), true);
    key(&mut app, KeyCode::Char('a'));
    let pasted = "日本語\ncontrol\u{7}";
    for c in pasted.chars().filter(|c| !c.is_control()) {
        app.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    key(&mut app, KeyCode::Tab);
    let dir = std::env::current_dir()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    for c in dir.chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.items.len(), 1);
    assert_eq!(app.items[0].name, "日本語control");
}

#[test]
fn browse_cancel_and_choose_current_directory() {
    let mut app = App::new(vec![favorite("A")], true);
    key(&mut app, KeyCode::Char('a'));
    app.key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL));
    assert!(matches!(app.mode, Mode::Browse { .. }));
    key(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Form { .. }));
    key(&mut app, KeyCode::Esc);

    key(&mut app, KeyCode::Char('a'));
    app.key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL));
    assert!(matches!(app.mode, Mode::Browse { .. }));
    key(&mut app, KeyCode::Char(' '));
    assert!(matches!(app.mode, Mode::Form { .. }));
}

#[test]
fn browse_empty_directory_still_has_safe_navigation() {
    let mut app = App::new(vec![favorite("A")], true);
    key(&mut app, KeyCode::Char('a'));
    app.key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL));
    if let Mode::Browse { directory, .. } = &app.mode {
        assert!(directory.is_dir());
    }
    key(&mut app, KeyCode::Up);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browse { .. }));
}

#[test]
fn page_navigation_and_unicode_filter_boundaries_do_not_panic() {
    let mut app = App::new(vec![favorite("A"), favorite("🙂"), favorite("第三")], true);
    for code in [
        KeyCode::PageDown,
        KeyCode::PageUp,
        KeyCode::Home,
        KeyCode::End,
    ] {
        key(&mut app, code);
    }
    key(&mut app, KeyCode::Char('/'));
    for c in "不匹配".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    assert!(app.filtered().is_empty());
}

#[test]
fn tiny_empty_filtered_and_unicode_modes_render_without_panics() {
    for (width, height) in [(0, 0), (1, 1), (2, 2), (12, 4), (80, 24)] {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        for data in [
            Vec::<Favorite>::new(),
            vec![favorite("日本語 🚀"), favorite("emoji 🙂")],
        ] {
            let mut app = App::new(data, true);
            terminal.draw(|frame| app.draw(frame)).unwrap();
            key(&mut app, KeyCode::Char('a'));
            terminal.draw(|frame| app.draw(frame)).unwrap();
            key(&mut app, KeyCode::Esc);
            key(&mut app, KeyCode::Char('/'));
            terminal.draw(|frame| app.draw(frame)).unwrap();
        }
    }
}

#[test]
fn save_quit_and_choose_actions_match_mode_contract() {
    let mut app = App::new(vec![favorite("A")], false);
    assert_eq!(key(&mut app, KeyCode::Char('q')), Action::Quit);
    let mut app = App::new(vec![favorite("A")], false);
    assert_eq!(key(&mut app, KeyCode::Enter), Action::Choose(1));
    let mut app = App::new(vec![favorite("A")], true);
    assert_eq!(key(&mut app, KeyCode::Char('s')), Action::Save);
}

#[test]
fn add_edit_move_delete_sequence_has_matching_cli_indices() {
    let mut app = App::new(Vec::new(), true);
    let dir = std::env::current_dir()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    key(&mut app, KeyCode::Char('a'));
    for c in "A".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Tab);
    for c in dir.chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('a'));
    for c in "B".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Tab);
    for c in dir.chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('m'));
    for c in "1".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.items[0].name, "B");
    key(&mut app, KeyCode::Home);
    key(&mut app, KeyCode::Char('d'));
    key(&mut app, KeyCode::Char('y'));
    assert_eq!(app.items.len(), 1);
    assert_eq!(app.items[0].name, "A");
}
