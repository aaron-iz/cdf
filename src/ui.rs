use crate::{Favorite, Store, add, edit, move_item, selected_path, validated_favorite, visible};
use anyhow::{Context, Result, ensure};
use crossterm::{
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Clear, Paragraph, Row, Table, TableState, Wrap},
};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Continue,
    Save,
    Quit,
    Choose(usize),
}

#[derive(Debug)]
pub enum Mode {
    List,
    Filter,
    Form {
        editing: Option<usize>,
        field: usize,
        name: String,
        path: String,
    },
    Move(String),
    Delete(usize),
    Discard,
    Browse {
        form: Box<Mode>,
        directory: PathBuf,
        entries: Vec<PathBuf>,
        selected: usize,
    },
}

pub struct App {
    pub items: Vec<Favorite>,
    original: Vec<Favorite>,
    pub mode: Mode,
    pub message: String,
    manager: bool,
    filter: String,
    selected: usize,
    table: TableState,
    resume_mode: Option<Box<Mode>>,
}

impl App {
    pub fn new(items: Vec<Favorite>, manager: bool) -> Self {
        Self {
            original: items.clone(),
            items,
            manager,
            mode: Mode::List,
            message: String::new(),
            filter: String::new(),
            selected: 0,
            table: TableState::default(),
            resume_mode: None,
        }
    }

    pub fn dirty(&self) -> bool {
        self.items != self.original
    }

    pub fn filtered(&self) -> Vec<usize> {
        let query = self.filter.to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                f.name.to_lowercase().contains(&query) || f.path.to_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn current(&self) -> Option<usize> {
        self.filtered().get(self.selected).copied()
    }

    fn result(&mut self, result: Result<()>) {
        self.message = match result {
            Ok(()) => "Updated draft. Press s to save.".into(),
            Err(error) => error.to_string(),
        };
    }

    pub fn key(&mut self, key: KeyEvent) -> Action {
        if key.kind == KeyEventKind::Release {
            return Action::Continue;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if self.dirty() {
                if !matches!(self.mode, Mode::Discard) {
                    self.resume_mode =
                        Some(Box::new(std::mem::replace(&mut self.mode, Mode::Discard)));
                }
                return Action::Continue;
            }
            return Action::Quit;
        }
        let mode = std::mem::replace(&mut self.mode, Mode::List);
        match mode {
            Mode::Filter => {
                self.mode = Mode::Filter;
                match key.code {
                    KeyCode::Esc => {
                        self.filter.clear();
                        self.mode = Mode::List;
                    }
                    KeyCode::Enter => self.mode = Mode::List,
                    KeyCode::Backspace => {
                        self.filter.pop();
                    }
                    KeyCode::Char(c) if !c.is_control() => self.filter.push(c),
                    _ => {}
                }
                self.selected = 0;
            }
            Mode::Discard => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => return Action::Quit,
                KeyCode::Char('n') | KeyCode::Esc => {
                    self.mode = self
                        .resume_mode
                        .take()
                        .map(|mode| *mode)
                        .unwrap_or(Mode::List);
                }
                _ => self.mode = Mode::Discard,
            },
            Mode::Delete(at) => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    self.items.remove(at);
                    self.selected = self.selected.min(self.filtered().len().saturating_sub(1));
                    self.message = "Removed from draft. Press s to save.".into();
                }
                KeyCode::Char('n') | KeyCode::Esc => {}
                _ => self.mode = Mode::Delete(at),
            },
            Mode::Move(mut value) => {
                match key.code {
                    KeyCode::Esc => return Action::Continue,
                    KeyCode::Enter => {
                        let result = value
                            .parse::<usize>()
                            .context("Enter a 1-based index")
                            .and_then(|to| {
                                let at = self.current().context("No favorite selected")?;
                                move_item(&mut self.items, at + 1, to)?;
                                self.filter.clear();
                                self.selected = to - 1;
                                Ok(())
                            });
                        if result.is_ok() {
                            self.result(result);
                            return Action::Continue;
                        }
                        self.result(result);
                    }
                    KeyCode::Backspace => {
                        value.pop();
                    }
                    KeyCode::Char(c) if c.is_ascii_digit() => value.push(c),
                    _ => {}
                }
                self.mode = Mode::Move(value);
            }
            Mode::Form {
                editing,
                mut field,
                mut name,
                mut path,
            } => {
                match key.code {
                    KeyCode::Esc => return Action::Continue,
                    KeyCode::Tab | KeyCode::BackTab => field = 1 - field,
                    KeyCode::Char('b') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        let directory = PathBuf::from(&path);
                        let directory = if directory.is_dir() {
                            directory
                        } else {
                            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                        };
                        let form = Mode::Form {
                            editing,
                            field: 1,
                            name,
                            path,
                        };
                        match browser_entries(&directory) {
                            Ok(entries) => {
                                self.mode = Mode::Browse {
                                    form: Box::new(form),
                                    directory,
                                    entries,
                                    selected: 0,
                                }
                            }
                            Err(error) => {
                                self.message = error.to_string();
                                self.mode = form;
                            }
                        }
                        return Action::Continue;
                    }
                    KeyCode::Enter => {
                        let favorite = if editing.is_some_and(|at| self.items[at].path == path) {
                            crate::validated_name(&name).map(|name| Favorite {
                                name: name.into(),
                                path: path.clone(),
                            })
                        } else {
                            validated_favorite(&name, &path)
                        };
                        let result = favorite.and_then(|item| {
                            if let Some(at) = editing {
                                edit(&mut self.items, at + 1, item)
                            } else {
                                add(&mut self.items, item, None)
                            }
                        });
                        if result.is_ok() {
                            self.filter.clear();
                            self.selected = editing.unwrap_or(self.items.len() - 1);
                            self.result(result);
                            return Action::Continue;
                        }
                        self.result(result);
                    }
                    KeyCode::Backspace => {
                        if field == 0 {
                            name.pop();
                        } else {
                            path.pop();
                        }
                    }
                    KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        if field == 0 {
                            name.clear();
                        } else {
                            path.clear();
                        }
                    }
                    KeyCode::Char(c)
                        if !c.is_control() && !key.modifiers.contains(KeyModifiers::CONTROL) =>
                    {
                        if field == 0 {
                            name.push(c);
                        } else {
                            path.push(c);
                        }
                    }
                    _ => {}
                }
                self.mode = Mode::Form {
                    editing,
                    field,
                    name,
                    path,
                };
            }
            Mode::Browse {
                mut form,
                mut directory,
                mut entries,
                mut selected,
            } => {
                match key.code {
                    KeyCode::Esc => {
                        self.mode = *form;
                        return Action::Continue;
                    }
                    KeyCode::Char(' ') => {
                        if let Mode::Form { name, path, .. } = form.as_mut() {
                            *path = directory.to_string_lossy().into();
                            if name.is_empty() {
                                *name = directory
                                    .file_name()
                                    .unwrap_or(directory.as_os_str())
                                    .to_string_lossy()
                                    .into();
                            }
                        }
                        self.mode = *form;
                        return Action::Continue;
                    }
                    KeyCode::Down => selected = (selected + 1).min(entries.len().saturating_sub(1)),
                    KeyCode::Up => selected = selected.saturating_sub(1),
                    KeyCode::Enter | KeyCode::Backspace => {
                        let next = if key.code == KeyCode::Backspace {
                            directory.parent().map(PathBuf::from)
                        } else {
                            entries.get(selected).cloned()
                        };
                        if let Some(next) = next {
                            match browser_entries(&next) {
                                Ok(next_entries) => {
                                    directory = next;
                                    entries = next_entries;
                                    selected = 0;
                                }
                                Err(error) => self.message = error.to_string(),
                            }
                        }
                    }
                    _ => {}
                }
                self.mode = Mode::Browse {
                    form,
                    directory,
                    entries,
                    selected,
                };
            }
            Mode::List => {
                let count = self.filtered().len();
                match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        self.selected = self.selected.saturating_sub(1)
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        self.selected = (self.selected + 1).min(count.saturating_sub(1))
                    }
                    KeyCode::Home => self.selected = 0,
                    KeyCode::End => self.selected = count.saturating_sub(1),
                    KeyCode::PageUp => self.selected = self.selected.saturating_sub(10),
                    KeyCode::PageDown => {
                        self.selected = (self.selected + 10).min(count.saturating_sub(1))
                    }
                    KeyCode::Char('/') => self.mode = Mode::Filter,
                    KeyCode::Esc if !self.filter.is_empty() => {
                        self.filter.clear();
                        self.selected = 0;
                    }
                    KeyCode::Char('q') | KeyCode::Esc => {
                        if self.dirty() {
                            self.mode = Mode::Discard;
                        } else {
                            return Action::Quit;
                        }
                    }
                    KeyCode::Enter if !self.manager => {
                        if let Some(at) = self.current() {
                            match selected_path(&self.items, at + 1) {
                                Ok(_) => return Action::Choose(at + 1),
                                Err(error) => self.message = error.to_string(),
                            }
                        }
                    }
                    KeyCode::Char('s') if self.manager => return Action::Save,
                    KeyCode::Char('a') if self.manager => {
                        self.mode = Mode::Form {
                            editing: None,
                            field: 0,
                            name: String::new(),
                            path: String::new(),
                        }
                    }
                    KeyCode::Char('e') if self.manager => {
                        if let Some(at) = self.current() {
                            self.mode = Mode::Form {
                                editing: Some(at),
                                field: 0,
                                name: self.items[at].name.clone(),
                                path: self.items[at].path.clone(),
                            };
                        }
                    }
                    KeyCode::Char('d') | KeyCode::Delete if self.manager => {
                        if let Some(at) = self.current() {
                            self.mode = Mode::Delete(at);
                        }
                    }
                    KeyCode::Char('m') if self.manager && self.current().is_some() => {
                        self.mode = Mode::Move(String::new())
                    }
                    KeyCode::Char('K') | KeyCode::Char('J') if self.manager => {
                        if let Some(at) = self.current() {
                            let to = if key.code == KeyCode::Char('K') {
                                at.saturating_sub(1)
                            } else {
                                (at + 1).min(self.items.len() - 1)
                            };
                            let result = move_item(&mut self.items, at + 1, to + 1);
                            self.filter.clear();
                            self.selected = to;
                            self.result(result);
                        }
                    }
                    _ => {}
                }
            }
        }
        Action::Continue
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let rows = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(4),
        ])
        .split(area);
        let title = format!(
            " cdf / {} {} | {} favorites ",
            if self.manager { "Manage" } else { "Navigate" },
            if self.dirty() { "*" } else { "" },
            self.items.len()
        );
        frame.render_widget(
            Paragraph::new(format!(
                "Search: {}{}",
                visible(&self.filter),
                if matches!(self.mode, Mode::Filter) {
                    "_"
                } else {
                    ""
                }
            ))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(title)
                    .border_style(Style::default().fg(Color::Cyan)),
            ),
            rows[0],
        );
        let filtered = self.filtered();
        let table_rows: Vec<_> = filtered
            .iter()
            .map(|&i| {
                Row::new(vec![
                    (i + 1).to_string(),
                    visible(&self.items[i].name),
                    visible(&self.items[i].path),
                ])
            })
            .collect();
        self.table.select(if filtered.is_empty() {
            None
        } else {
            Some(self.selected.min(filtered.len() - 1))
        });
        let table = Table::new(
            table_rows,
            [
                Constraint::Length(6),
                Constraint::Percentage(30),
                Constraint::Min(10),
            ],
        )
        .header(Row::new(["Index", "Name", "Directory"]).style(Style::default().fg(Color::Cyan)))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(if filtered.is_empty() {
                    " No matches / add with a "
                } else {
                    " Favorites "
                }),
        )
        .row_highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
        frame.render_stateful_widget(table, rows[1], &mut self.table);
        let help = if self.manager {
            "a Add  e Edit  d Delete  K/J Reorder  m Move to index  / Search\ns Save & close  q Quit  Up/Down Select  Ctrl+C Cancel"
        } else {
            "Enter Navigate  / Search  Up/Down Select  Home/End  q/Esc Cancel"
        };
        frame.render_widget(
            Paragraph::new(format!("{help}\n{}", visible(&self.message)))
                .wrap(Wrap { trim: false }),
            rows[2],
        );
        let popup = match &self.mode {
            Mode::Form {
                editing,
                field,
                name,
                path,
            } => Some((
                if editing.is_some() {
                    " Edit favorite "
                } else {
                    " Add favorite "
                },
                format!(
                    "{} Name: {}\n{} Path: {}\n\nTab Switch field | Ctrl+U Clear field\nCtrl+B Browse directories | Enter Apply | Esc Cancel",
                    if *field == 0 { ">" } else { " " },
                    visible(name),
                    if *field == 1 { ">" } else { " " },
                    visible(path)
                ),
            )),
            Mode::Move(value) => Some((
                " Move favorite ",
                format!(
                    "Final index (1..={}): {value}_\n\nEnter Apply | Esc Cancel",
                    self.items.len()
                ),
            )),
            Mode::Delete(at) => Some((
                " Remove favorite? ",
                format!(
                    "Remove '{}' from the draft?\ny Confirm | n/Esc Cancel",
                    visible(&self.items[*at].name)
                ),
            )),
            Mode::Discard => Some((
                " Unsaved changes ",
                "Discard all changes?\ny Discard | n/Esc Keep editing".into(),
            )),
            Mode::Browse {
                directory,
                entries,
                selected,
                ..
            } => {
                let start = selected.saturating_sub(5);
                let names: Vec<_> = entries
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(10)
                    .map(|(i, p)| {
                        format!(
                            "{} {}",
                            if i == *selected { ">" } else { " " },
                            visible(&p.file_name().unwrap_or_default().to_string_lossy())
                        )
                    })
                    .collect();
                Some((
                    " Browse directories ",
                    format!(
                        "{}\n{}\n\nEnter Open | Backspace Parent\nSpace Choose current folder | Esc Cancel",
                        visible(&directory.display().to_string()),
                        names.join("\n")
                    ),
                ))
            }
            _ => None,
        };
        if let Some((title, text)) = popup {
            let width = area.width.saturating_sub(4).min(88);
            let height = area.height.saturating_sub(2).min(19);
            let popup = Rect::new(
                area.x + (area.width - width) / 2,
                area.y + (area.height - height) / 2,
                width,
                height,
            );
            frame.render_widget(Clear, popup);
            frame.render_widget(
                Paragraph::new(text).wrap(Wrap { trim: false }).block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(title)
                        .border_style(Style::default().fg(Color::Cyan)),
                ),
                popup,
            );
        }
    }
}

fn browser_entries(directory: &std::path::Path) -> Result<Vec<PathBuf>> {
    let mut entries = std::fs::read_dir(directory)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    entries.sort_by_key(|path| path.file_name().map(|s| s.to_ascii_lowercase()));
    Ok(entries)
}

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stderr(),
            DisableBracketedPaste,
            LeaveAlternateScreen,
            crossterm::cursor::Show
        );
    }
}

fn interactive(mut app: App, store: Option<&Store>) -> Result<Option<usize>> {
    ensure!(
        io::stdin().is_terminal() && io::stderr().is_terminal(),
        "This interface requires an interactive terminal; use `cdf list`, `cdf add`, or `cdf path INDEX`"
    );
    enable_raw_mode()?;
    let _restore = Restore;
    execute!(io::stderr(), EnterAlternateScreen, EnableBracketedPaste)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stderr()))?;
    terminal.clear()?;
    loop {
        let action = event_cycle(
            &mut app,
            |app| {
                terminal.draw(|frame| app.draw(frame))?;
                Ok(())
            },
            || event::read().map_err(Into::into),
            || event::poll(EVENT_DRAIN_TIMEOUT).map_err(Into::into),
        )?;
        match action {
            Action::Continue => {}
            Action::Quit => return Ok(None),
            Action::Choose(at) => return Ok(Some(at)),
            Action::Save => {
                if let Some(store) = store {
                    match store.save_if_unchanged(&app.original, &app.items) {
                        Ok(()) => return Ok(None),
                        Err(error) => app.message = format!("{error:#}"),
                    }
                }
            }
        }
    }
}

const MAX_EVENTS_PER_FRAME: usize = 256;
const EVENT_DRAIN_TIMEOUT: Duration = Duration::from_millis(16);

fn handle_event(app: &mut App, event: Event) -> Action {
    match event {
        Event::Key(key) => app.key(key),
        Event::Paste(text) => {
            for c in text.chars().filter(|c| !c.is_control()) {
                // Pasted text must never trigger list commands or confirmations.
                if matches!(app.mode, Mode::Form { .. } | Mode::Filter | Mode::Move(_)) {
                    app.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
                }
            }
            Action::Continue
        }
        _ => Action::Continue,
    }
}

fn event_cycle(
    app: &mut App,
    render: impl FnMut(&mut App) -> Result<()>,
    read: impl FnMut() -> Result<Event>,
    ready: impl FnMut() -> Result<bool>,
) -> Result<Action> {
    event_cycle_with_budget(app, render, read, ready, Instant::now)
}

fn event_cycle_with_budget(
    app: &mut App,
    mut render: impl FnMut(&mut App) -> Result<()>,
    mut read: impl FnMut() -> Result<Event>,
    mut ready: impl FnMut() -> Result<bool>,
    mut now: impl FnMut() -> Instant,
) -> Result<Action> {
    render(app)?;
    // Bounded draining keeps terminal output from accumulating one frame per queued event.
    let started = now();
    let mut action = handle_event(app, read()?);
    let mut handled = 1;
    while handled < MAX_EVENTS_PER_FRAME
        && now().duration_since(started) < EVENT_DRAIN_TIMEOUT
        && action == Action::Continue
        && ready()?
    {
        action = handle_event(app, read()?);
        handled += 1;
    }
    Ok(action)
}

pub fn manage(store: &Store) -> Result<()> {
    interactive(App::new(store.load()?, true), Some(store))?;
    Ok(())
}

pub fn pick(items: &[Favorite]) -> Result<Option<usize>> {
    // Check terminal first so piped invocations always fail predictably.
    ensure!(
        io::stdin().is_terminal() && io::stderr().is_terminal(),
        "Picker requires an interactive terminal; use `cdf path INDEX`"
    );
    ensure!(
        !items.is_empty(),
        "No favorites yet. Run `cdf --manage` or `cdf add NAME PATH`"
    );
    interactive(App::new(items.to_vec(), false), None)
}

#[cfg(test)]
mod event_loop_tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque};

    fn press(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn sustained_input_is_batched_into_bounded_number_of_frames() {
        let mut app = App::new(Vec::new(), true);
        let events = RefCell::new(VecDeque::new());
        for _ in 0..300 {
            events.borrow_mut().push_back(press(KeyCode::Down));
            events.borrow_mut().push_back(press(KeyCode::Up));
        }
        events.borrow_mut().push_back(press(KeyCode::Char('s')));
        let mut frames = 0;
        let mut consumed = 0;

        loop {
            let action = event_cycle(
                &mut app,
                |_| {
                    frames += 1;
                    Ok(())
                },
                || {
                    let event = events.borrow_mut().pop_front().context("missing event")?;
                    consumed += 1;
                    Ok(event)
                },
                || Ok(!events.borrow().is_empty()),
            )
            .unwrap();
            if action != Action::Continue {
                break;
            }
        }

        assert_eq!(frames, 3);
        assert_eq!(consumed, 601);
        assert!(events.borrow().is_empty());
    }

    #[test]
    fn batch_limit_leaves_the_next_event_for_the_next_frame() {
        let mut app = App::new(Vec::new(), true);
        let events = RefCell::new(VecDeque::from_iter(
            std::iter::repeat_with(|| press(KeyCode::Down)).take(MAX_EVENTS_PER_FRAME + 1),
        ));

        assert_eq!(
            event_cycle(
                &mut app,
                |_| Ok(()),
                || events.borrow_mut().pop_front().context("missing event"),
                || Ok(!events.borrow().is_empty()),
            )
            .unwrap(),
            Action::Continue
        );
        assert_eq!(events.borrow().len(), 1);
    }

    #[test]
    fn batch_time_limit_prevents_continuous_input_from_starving_redraw() {
        let mut app = App::new(Vec::new(), true);
        let base = Instant::now();
        let mut ticks = 0;
        let action = event_cycle_with_budget(
            &mut app,
            |_| Ok(()),
            || Ok(press(KeyCode::Down)),
            || Ok(true),
            || {
                ticks += 1;
                if ticks == 1 {
                    base
                } else {
                    base + EVENT_DRAIN_TIMEOUT
                }
            },
        )
        .unwrap();

        assert_eq!(action, Action::Continue);
        assert_eq!(ticks, 2);
    }

    #[test]
    fn terminal_action_does_not_consume_queued_followup_events() {
        let mut app = App::new(Vec::new(), true);
        let events = RefCell::new(VecDeque::from([
            press(KeyCode::Char('s')),
            press(KeyCode::Char('q')),
        ]));

        let action = event_cycle(
            &mut app,
            |_| Ok(()),
            || events.borrow_mut().pop_front().context("missing event"),
            || Ok(!events.borrow().is_empty()),
        )
        .unwrap();

        assert_eq!(action, Action::Save);
        assert_eq!(events.borrow().len(), 1);
    }
}
