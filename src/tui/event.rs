use super::{palette::Palette, ui::UiLayout};
use crate::app::{
    action::Action,
    state::{App, View},
};
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use std::{io, time::Duration};

pub fn read_action(
    app: &App,
    palette: &mut Option<Palette>,
    layout: &UiLayout,
) -> io::Result<Option<Action>> {
    if !event::poll(Duration::from_millis(50))? {
        return Ok(None);
    }
    match event::read()? {
        Event::Key(key) => Ok(dispatch_key(key, app, palette)),
        Event::Mouse(mouse) if app.mouse_enabled && palette.is_none() && !app.show_help => {
            Ok(dispatch_mouse(mouse, app, layout))
        }
        Event::Resize(..) => Ok(Some(Action::Redraw)),
        _ => Ok(None),
    }
}

fn dispatch_mouse(mouse: MouseEvent, app: &App, layout: &UiLayout) -> Option<Action> {
    match mouse.kind {
        MouseEventKind::ScrollDown => Some(Action::MoveDown),
        MouseEventKind::ScrollUp => Some(Action::MoveUp),
        MouseEventKind::Down(MouseButton::Left) => {
            if let Some(bar) = layout.progress_bar
                && mouse.row == bar.y
                && mouse.column >= bar.x
                && mouse.column < bar.x + bar.width
                && bar.width > 0
                && let Some(track) = &app.opened
                && track.duration_secs > 0
            {
                let offset = u64::from(mouse.column - bar.x);
                let width = u64::from(bar.width.max(1));
                let target = offset.saturating_mul(track.duration_secs) / width;
                return Some(Action::SeekTo(target));
            }
            if let Some(table) = layout.table_rows
                && mouse.column >= table.x
                && mouse.column < table.x + table.width
                && mouse.row >= table.y
                && mouse.row < table.y + table.height
            {
                let row_height = layout.row_height.max(1);
                let row = layout.table_offset + usize::from((mouse.row - table.y) / row_height);
                if app.selected == Some(row) {
                    return Some(Action::OpenTrack);
                }
                return Some(Action::SelectRow(row));
            }
            None
        }
        _ => None,
    }
}

fn dispatch_key(key: KeyEvent, app: &App, palette: &mut Option<Palette>) -> Option<Action> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        return Some(Action::Quit);
    }
    if palette.is_some() {
        return Palette::handle_key(palette, key, app);
    }
    if !app.show_help
        && !app.editing
        && !app.filter_editing
        && key.code == KeyCode::Char(':')
        && key.modifiers.difference(KeyModifiers::SHIFT).is_empty()
    {
        *palette = Some(Palette::default());
        return Some(Action::Redraw);
    }
    map_key(key, app)
}

fn map_key(key: KeyEvent, app: &App) -> Option<Action> {
    let text_input = app.editing || app.filter_editing;
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return match key.code {
            KeyCode::Char('u') if text_input && !app.show_help => Some(Action::ClearQuery),
            _ => None,
        };
    }
    if app.show_help {
        return match key.code {
            KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Esc => Some(Action::Back),
            _ => None,
        };
    }
    if text_input {
        return match key.code {
            KeyCode::Esc => Some(Action::Back),
            KeyCode::Enter => Some(Action::SubmitSearch),
            KeyCode::Backspace => Some(Action::Backspace),
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::ALT) => {
                Some(Action::Insert(c))
            }
            _ => None,
        };
    }
    shortcut(key.code, app)
}

pub(super) fn shortcut(code: KeyCode, app: &App) -> Option<Action> {
    let seek = app.seek_step() as i64;
    match code {
        KeyCode::Char('q') | KeyCode::Esc => Some(Action::Back),
        KeyCode::Char('?') => Some(Action::ToggleHelp),
        KeyCode::Char('/') => Some(Action::FocusSearch),
        KeyCode::Char('F') if matches!(app.view, View::Search | View::Queue) => {
            Some(Action::FocusFilter)
        }
        KeyCode::Char('M') if app.view == View::Search => Some(Action::LoadMore),
        KeyCode::Char('R') => Some(Action::CycleRepeat),
        KeyCode::Char('S') => Some(Action::ShuffleQueue),
        KeyCode::Char('c') if app.view == View::Queue => Some(Action::ClearQueue),
        KeyCode::Left if app.view == View::Discover => Some(Action::DiscoverGroup(-1)),
        KeyCode::Right if app.view == View::Discover => Some(Action::DiscoverGroup(1)),
        KeyCode::Left if app.view == View::NowPlaying => Some(Action::SeekRelative(-seek)),
        KeyCode::Right if app.view == View::NowPlaying => Some(Action::SeekRelative(seek)),
        KeyCode::Char(' ') => Some(Action::TogglePause),
        KeyCode::Char('+') | KeyCode::Char('=') => Some(Action::VolumeUp),
        KeyCode::Char('-') | KeyCode::Char('_') => Some(Action::VolumeDown),
        KeyCode::Char('m') => Some(Action::ToggleMute),
        KeyCode::Char('s') => Some(Action::StopPlayback),
        KeyCode::Char('e') => Some(Action::Enqueue),
        KeyCode::Char('E') if matches!(app.view, View::Search | View::Queue) => {
            Some(Action::QueueNext)
        }
        KeyCode::Char('J') if app.view == View::Queue => Some(Action::MoveQueued(1)),
        KeyCode::Char('K') if app.view == View::Queue => Some(Action::MoveQueued(-1)),
        KeyCode::Char('[') => Some(Action::PreviousTrack),
        KeyCode::Delete if app.view == View::Queue => Some(Action::RemoveQueued),
        KeyCode::Char('l') => Some(Action::ToggleLyrics),
        KeyCode::Char('p') => Some(Action::ShowPlayer),
        KeyCode::Char('P') => Some(Action::CycleProvider),
        KeyCode::Char('b') => Some(Action::ShowQueue),
        KeyCode::Char('r') => Some(Action::ShufflePlay),
        KeyCode::Char('f') => Some(Action::ToggleFavorite),
        KeyCode::Char('L') => Some(Action::Login),
        KeyCode::Char('d') => Some(Action::Discover),
        KeyCode::Char('n') => Some(Action::NextTrack),
        KeyCode::Tab => Some(Action::ToggleSearchKind),
        KeyCode::Char('a') if app.view == View::Search => Some(Action::PlayAll),
        _ if app.view == View::NowPlaying => None,
        KeyCode::Char('j') | KeyCode::Down => Some(Action::MoveDown),
        KeyCode::Char('k') | KeyCode::Up => Some(Action::MoveUp),
        KeyCode::Char('g') | KeyCode::Home => Some(Action::First),
        KeyCode::Char('G') | KeyCode::End => Some(Action::Last),
        KeyCode::Enter => Some(Action::OpenTrack),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(code: KeyCode, app: &App, palette: &mut Option<Palette>) -> Option<Action> {
        dispatch_key(KeyEvent::new(code, KeyModifiers::NONE), app, palette)
    }

    #[test]
    fn palette_consumes_text_and_runs_the_selected_command() {
        let app = App::default();
        let mut palette = None;
        assert!(matches!(
            press(KeyCode::Char(':'), &app, &mut palette),
            Some(Action::Redraw)
        ));
        for ch in "OPEN quEuEé".chars() {
            assert!(matches!(
                press(KeyCode::Char(ch), &app, &mut palette),
                Some(Action::Redraw)
            ));
        }
        assert!(press(KeyCode::Enter, &app, &mut palette).is_none());
        assert!(palette.is_some());
        press(KeyCode::Backspace, &app, &mut palette);
        assert!(matches!(
            press(KeyCode::Enter, &app, &mut palette),
            Some(Action::ShowQueue)
        ));
        assert!(palette.is_none());
        assert!(app.query.is_empty());
    }

    #[test]
    fn palette_closes_without_changing_the_view_and_leaves_other_modes_alone() {
        let mut app = App::default();
        let mut palette = None;
        press(KeyCode::Char(':'), &app, &mut palette);
        press(KeyCode::Char('q'), &app, &mut palette);
        assert!(palette.is_some());
        assert!(matches!(
            press(KeyCode::Esc, &app, &mut palette),
            Some(Action::Redraw)
        ));
        assert!(palette.is_none());
        app.update(Action::FocusSearch);
        assert!(matches!(
            press(KeyCode::Char(':'), &app, &mut palette),
            Some(Action::Insert(':'))
        ));
        app.update(Action::Back);
        app.update(Action::ToggleHelp);
        assert!(press(KeyCode::Char(':'), &app, &mut palette).is_none());
        assert!(palette.is_none());
        app.update(Action::ToggleHelp);
        press(KeyCode::Char(':'), &app, &mut palette);
        assert!(matches!(
            dispatch_key(
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                &app,
                &mut palette
            ),
            Some(Action::Quit)
        ));
    }

    #[test]
    fn palette_only_commands_and_navigation_use_the_actual_queue() {
        let mut app = App::default();
        let track = crate::provider::Track {
            provider: crate::provider::ProviderId::Mock,
            id: "1".into(),
            title: "Track".into(),
            artist: String::new(),
            album: String::new(),
            duration_secs: 90,
        };
        app.queue = [track.clone(), track].into();
        app.update(Action::ShowQueue);
        let mut palette = None;
        press(KeyCode::Char(':'), &app, &mut palette);
        for ch in "session".chars() {
            press(KeyCode::Char(ch), &app, &mut palette);
        }
        press(KeyCode::Down, &app, &mut palette);
        assert!(matches!(
            press(KeyCode::Enter, &app, &mut palette),
            Some(Action::RestoreQueue(None))
        ));
        press(KeyCode::Char(':'), &app, &mut palette);
        for ch in "session".chars() {
            press(KeyCode::Char(ch), &app, &mut palette);
        }
        assert!(matches!(
            press(KeyCode::Enter, &app, &mut palette),
            Some(Action::SaveQueue(None))
        ));
        for (key, direction) in [('J', 1), ('K', -1)] {
            assert!(
                matches!(press(KeyCode::Char(key), &app, &mut palette), Some(Action::MoveQueued(d)) if d == direction)
            );
        }
        assert!(matches!(
            press(KeyCode::Char('E'), &app, &mut palette),
            Some(Action::QueueNext)
        ));
        assert!(matches!(
            press(KeyCode::Char('['), &app, &mut palette),
            Some(Action::PreviousTrack)
        ));
    }

    #[test]
    fn volume_shortcuts_are_global_but_not_in_text_entry() {
        let app = App::default();
        for (key, action) in [
            (KeyCode::Char('+'), Action::VolumeUp),
            (KeyCode::Char('='), Action::VolumeUp),
            (KeyCode::Char('-'), Action::VolumeDown),
            (KeyCode::Char('_'), Action::VolumeDown),
            (KeyCode::Char('m'), Action::ToggleMute),
        ] {
            let got = map_key(KeyEvent::new(key, KeyModifiers::NONE), &app);
            assert!(
                matches!((&got, &action), (Some(a), b) if std::mem::discriminant(a) == std::mem::discriminant(b)),
                "{key:?} should map to its volume action"
            );
        }
        // While editing a query, the same keys must stay literal text.
        let mut editing = App::default();
        editing.update(Action::FocusSearch);
        assert!(matches!(
            map_key(
                KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE),
                &editing
            ),
            Some(Action::Insert('m'))
        ));
    }

    #[test]
    fn player_transport_shortcuts() {
        let mut app = App::default();
        app.update(Action::ShowPlayer);
        app.view = View::NowPlaying;
        for (key, delta) in [(KeyCode::Left, -10), (KeyCode::Right, 10)] {
            assert!(
                matches!(map_key(KeyEvent::new(key, KeyModifiers::NONE), &app), Some(Action::SeekRelative(d)) if d == delta)
            );
        }
        assert!(matches!(
            map_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE), &app),
            Some(Action::TogglePause)
        ));
        assert!(matches!(
            map_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE), &app),
            Some(Action::ToggleLyrics)
        ));
    }
    #[test]
    fn text_entry_does_not_trigger_shortcuts() {
        let mut app = App::default();
        app.update(Action::FocusSearch);
        for c in ['q', '/', '?', 'j', 'é', 'l', 'P', ' '] {
            assert!(
                matches!(map_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE), &app), Some(Action::Insert(value)) if value == c)
            );
        }
        assert!(matches!(
            dispatch_key(
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                &app,
                &mut None,
            ),
            Some(Action::Quit)
        ));
        app.editing = false;
        assert!(matches!(
            map_key(KeyEvent::new(KeyCode::Char('P'), KeyModifiers::NONE), &app),
            Some(Action::CycleProvider)
        ));
    }

    #[test]
    fn named_queue_palette_and_mouse_hit_testing_work() {
        let mut app = App::default();
        app.queue.push_back(crate::provider::Track {
            provider: crate::provider::ProviderId::Mock,
            id: "mock:1".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            album: String::new(),
            duration_secs: 200,
        });
        let mut palette = None;
        press(KeyCode::Char(':'), &app, &mut palette);
        for ch in "save queue focus".chars() {
            press(KeyCode::Char(ch), &app, &mut palette);
        }
        assert!(matches!(
            press(KeyCode::Enter, &app, &mut palette),
            Some(Action::SaveQueue(Some(name))) if name == "focus"
        ));
        press(KeyCode::Char(':'), &app, &mut palette);
        for ch in "load queue focus".chars() {
            press(KeyCode::Char(ch), &app, &mut palette);
        }
        assert!(matches!(
            press(KeyCode::Enter, &app, &mut palette),
            Some(Action::RestoreQueue(Some(name))) if name == "focus"
        ));

        app.opened = app.queue.front().cloned();
        let layout = UiLayout {
            progress_bar: Some(ratatui::layout::Rect::new(10, 5, 20, 1)),
            table_rows: Some(ratatui::layout::Rect::new(0, 10, 40, 5)),
            table_offset: 2,
            row_height: 1,
        };
        let click_bar = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 20,
            row: 5,
            modifiers: KeyModifiers::NONE,
        };
        assert!(matches!(
            dispatch_mouse(click_bar, &app, &layout),
            Some(Action::SeekTo(100))
        ));
        let click_row = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 5,
            row: 11,
            modifiers: KeyModifiers::NONE,
        };
        assert!(matches!(
            dispatch_mouse(click_row, &app, &layout),
            Some(Action::SelectRow(3))
        ));
    }
}
