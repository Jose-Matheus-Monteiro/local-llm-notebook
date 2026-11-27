use super::{App, LibraryFocus, MenuAction, View};
use crate::store::{Notebook, SearchScope};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn press(app: &mut App, code: KeyCode) {
    assert!(!app.key(KeyEvent::new(code, KeyModifiers::NONE)));
}

#[test]
fn tabs_cycle_through_the_library_and_search_in_both_directions() {
    let temp = tempfile::tempdir().unwrap();
    let notebook = Notebook::new(temp.path().join("index.sqlite3")).unwrap();
    for manage_catalog in [true, false] {
        let mut app = App::new(notebook.clone(), manage_catalog).unwrap();
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.library_focus, LibraryFocus::Agents);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.view, View::Search);

        press(&mut app, KeyCode::Tab);
        if manage_catalog {
            assert_eq!(app.active_menu(), Some(MenuAction::Notebooks));
            assert!(app.notebooks.is_some());
            press(&mut app, KeyCode::Tab);
        }
        assert_eq!(app.active_menu(), Some(MenuAction::Settings));
        assert!(app.settings.is_some());

        press(&mut app, KeyCode::Tab);
        assert_eq!(app.active_menu(), Some(MenuAction::Database));
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.view, View::Library);
        assert_eq!(app.active_menu(), None);
        if manage_catalog {
            assert_eq!(app.library_focus, LibraryFocus::Notebooks);
            press(&mut app, KeyCode::Tab);
            assert_eq!(app.library_focus, LibraryFocus::Documents);
            press(&mut app, KeyCode::BackTab);
            assert_eq!(app.library_focus, LibraryFocus::Notebooks);
        } else {
            assert_eq!(app.library_focus, LibraryFocus::Documents);
        }
        press(&mut app, KeyCode::BackTab);
        assert_eq!(app.active_menu(), Some(MenuAction::Database));
        press(&mut app, KeyCode::BackTab);
        assert_eq!(app.active_menu(), Some(MenuAction::Settings));
        press(&mut app, KeyCode::BackTab);
        if manage_catalog {
            assert_eq!(app.active_menu(), Some(MenuAction::Notebooks));
            press(&mut app, KeyCode::BackTab);
        }
        assert_eq!(app.view, View::Search);
        assert_eq!(app.active_menu(), None);
        press(&mut app, KeyCode::BackTab);
        assert_eq!(app.library_focus, LibraryFocus::Agents);
    }
}

#[test]
fn settings_saves_search_scope_and_returns_to_the_settings_screen() {
    let temp = tempfile::tempdir().unwrap();
    let notebook = Notebook::new(temp.path().join("index.sqlite3")).unwrap();
    let mut app = App::new(notebook, true).unwrap();
    let second = app
        .catalog
        .as_ref()
        .unwrap()
        .create("Pesquisa", "")
        .unwrap();

    press(&mut app, KeyCode::Char('c'));
    assert!(app.settings.is_some());
    press(&mut app, KeyCode::Enter);
    assert!(app.scope_screen.is_some());
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    assert!(app.scope_screen.is_none());
    assert!(app.settings.is_some());
    assert_eq!(
        app.catalog.as_ref().unwrap().search_scope().unwrap(),
        SearchScope::Notebook(second.id().to_owned())
    );

    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.catalog.as_ref().unwrap().search_scope().unwrap(),
        SearchScope::All
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.settings.is_none());
}

#[test]
fn database_and_base_tabs_can_be_opened_with_the_menu_shortcuts() {
    let temp = tempfile::tempdir().unwrap();
    let notebook = Notebook::new(temp.path().join("index.sqlite3")).unwrap();
    let mut app = App::new(notebook, true).unwrap();
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(app.active_menu(), Some(MenuAction::Database));
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.active_menu(), None);
    assert_eq!(app.view, View::Search);
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.view, View::Library);
    assert_eq!(app.library_focus, LibraryFocus::Documents);
}
