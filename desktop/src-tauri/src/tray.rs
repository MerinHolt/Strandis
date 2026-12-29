//! System tray icon, its Russian menu, and tray action handling.

use std::sync::Arc;

use strandis_core::Core;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::shell_state::ShellState;

const TRAY_ID: &str = "main";
const TRAY_TOOLTIP: &str = "Strandis";
const MENU_OPEN: &str = "tray_open";
const MENU_STOP_HOST: &str = "tray_stop_host";
const MENU_QUIT: &str = "tray_quit";

/// Action triggered by a tray menu item or icon click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    StopHost,
    Quit,
    Ignore,
}

/// Maps a tray menu item id to its action.
pub fn action_for_menu_id(id: &str) -> TrayAction {
    match id {
        MENU_OPEN => TrayAction::Open,
        MENU_STOP_HOST => TrayAction::StopHost,
        MENU_QUIT => TrayAction::Quit,
        _ => TrayAction::Ignore,
    }
}

/// Maps a tray icon click to an action: left-button release opens the window.
pub fn action_for_click(button: MouseButton, state: MouseButtonState) -> TrayAction {
    match (button, state) {
        (MouseButton::Left, MouseButtonState::Up) => TrayAction::Open,
        _ => TrayAction::Ignore,
    }
}

fn action_for_tray_event(event: &TrayIconEvent) -> TrayAction {
    match event {
        TrayIconEvent::Click {
            button,
            button_state,
            ..
        } => action_for_click(*button, *button_state),
        _ => TrayAction::Ignore,
    }
}

fn open_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        eprintln!("[strandis] tray: main window not found");
        return;
    };
    if let Err(error) = window.show() {
        eprintln!("[strandis] tray: failed to show main window: {error}");
    }
    if let Err(error) = window.unminimize() {
        eprintln!("[strandis] tray: failed to unminimize main window: {error}");
    }
    if let Err(error) = window.set_focus() {
        eprintln!("[strandis] tray: failed to focus main window: {error}");
    }
}

fn stop_host(core: Arc<Core>, shell: Arc<ShellState>) {
    tauri::async_runtime::spawn(async move {
        match core.host_stop().await {
            Ok(status) => shell.set_host_running(status.running),
            Err(error) => {
                eprintln!("[strandis] tray: failed to stop host: {error}");
                match core.host_get_status().await {
                    Ok(status) => shell.set_host_running(status.running),
                    Err(error) => {
                        eprintln!(
                            "[strandis] tray: failed to read host status after stop error: {error}"
                        );
                    }
                }
            }
        }
    });
}

/// Builds the system tray icon with its menu and event handlers.
///
/// Returns an error only when tray construction fails; a missing default
/// window icon is logged and leaves the app running without a tray icon.
pub fn build(app: &AppHandle, core: Arc<Core>, shell: Arc<ShellState>) -> tauri::Result<()> {
    let Some(icon) = app.default_window_icon().cloned() else {
        eprintln!("[strandis] tray: default window icon is missing; skipping tray icon");
        return Ok(());
    };

    let open_item = MenuItem::with_id(app, MENU_OPEN, "Открыть Strandis", true, None::<&str>)?;
    let stop_item = MenuItem::with_id(app, MENU_STOP_HOST, "Остановить хост", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, "Выход", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open_item, &stop_item, &separator, &quit_item])?;

    let menu_core = Arc::clone(&core);
    let menu_shell = Arc::clone(&shell);

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip(TRAY_TOOLTIP)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(
            move |app, event| match action_for_menu_id(event.id().as_ref()) {
                TrayAction::Open => open_main_window(app),
                TrayAction::StopHost => stop_host(Arc::clone(&menu_core), Arc::clone(&menu_shell)),
                TrayAction::Quit => app.exit(0),
                TrayAction::Ignore => {}
            },
        )
        .on_tray_icon_event(move |tray, event| {
            if action_for_tray_event(&event) == TrayAction::Open {
                open_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_to_actions() {
        assert_eq!(action_for_menu_id("tray_open"), TrayAction::Open);
        assert_eq!(action_for_menu_id("tray_stop_host"), TrayAction::StopHost);
        assert_eq!(action_for_menu_id("tray_quit"), TrayAction::Quit);
        assert_eq!(action_for_menu_id("unknown"), TrayAction::Ignore);
        assert_eq!(action_for_menu_id(""), TrayAction::Ignore);
    }

    #[test]
    fn left_button_release_opens_window() {
        assert_eq!(
            action_for_click(MouseButton::Left, MouseButtonState::Up),
            TrayAction::Open
        );
        assert_eq!(
            action_for_click(MouseButton::Left, MouseButtonState::Down),
            TrayAction::Ignore
        );
        assert_eq!(
            action_for_click(MouseButton::Right, MouseButtonState::Up),
            TrayAction::Ignore
        );
        assert_eq!(
            action_for_click(MouseButton::Middle, MouseButtonState::Up),
            TrayAction::Ignore
        );
    }
}
