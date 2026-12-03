mod commands;
mod watcher;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};

pub const TRAY_ID: &str = "main";

pub struct AppState {
    /// `None` when wslc.exe could not be found.
    pub wslc: Option<wslc::Wslc>,
    pub watcher: watcher::Watcher,
    pub streams: commands::Streams,
    pub terminals: commands::Terminals,
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
    app.state::<AppState>().watcher.start(app.clone());
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be registered first: a second launch only focuses the running instance.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main_window(app)))
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            wslc: wslc::Wslc::locate().ok(),
            watcher: Default::default(),
            streams: Default::default(),
            terminals: Default::default(),
        })
        .setup(|app| {
            let show = MenuItem::with_id(app, "show", "Show WSLC Desktop", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            TrayIconBuilder::with_id(TRAY_ID)
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("WSLC Desktop")
                .menu(&Menu::with_items(app, &[&show, &quit])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "show" => show_main_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        show_main_window(tray.app_handle());
                    }
                })
                .build(app)?;
            app.state::<AppState>().watcher.start(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps the app in the tray, and stops watching so the
            // Session's VM can idle out (we never keep it alive from the tray).
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                let state = window.state::<AppState>();
                state.watcher.stop();
                state.streams.stop_all();
                state.terminals.stop_all();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::environment,
            commands::session_state,
            commands::session_start,
            commands::session_stop,
            commands::snapshot,
            commands::container_action,
            commands::remove_container,
            commands::remove_image,
            commands::inspect,
            commands::run_container,
            commands::terminal_start,
            commands::terminal_write,
            commands::terminal_resize,
            commands::terminal_stop,
            commands::preview_command,
            commands::pull_image,
            commands::logs_start,
            commands::stream_stop,
            commands::open_settings_file,
            commands::run_wsl_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
