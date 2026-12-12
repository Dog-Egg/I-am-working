//! Application tray and window-shell integration.

use std::sync::{Arc, Mutex};

use tauri::{
    include_image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager, WebviewUrl, WebviewWindowBuilder,
};

use crate::app::state::AppState;
use crate::features::nosleep::inhibitor::stop_sleep_inhibitor;
use crate::features::nosleep::tray::{create_nosleep_tray, handle_guard_menu_event};
use crate::features::work_timer::storage::flush_pending_work;
use crate::features::work_timer::tray::update_tray_title;
use crate::settings::models::AppSettings;

pub(crate) const TRAY_ID: &str = "work-time";

enum WindowAction {
    Toggle,
    ShowStats,
    ShowSettings,
    ShowLog,
}

fn window_handler(app: &App) -> impl Fn(WindowAction) + Clone + Send + Sync + 'static {
    let app = app.handle().clone();
    let handle = move |action| {
        let result = match action {
            WindowAction::ShowLog => show_log_window(&app),
            WindowAction::Toggle => toggle_window(&app),
            WindowAction::ShowStats => show_tab(&app, "stats"),
            WindowAction::ShowSettings => show_tab(&app, "settings"),
        };
        if let Err(err) = result {
            eprintln!("failed to update window: {err}");
        }
    };

    #[cfg(not(windows))]
    {
        handle
    }
    #[cfg(windows)]
    {
        // WebView2 creation must run outside synchronous tray callbacks.
        let (send, requests) = std::sync::mpsc::channel();
        std::thread::spawn(move || requests.into_iter().for_each(handle));
        move |action| {
            let _ = send.send(action);
        }
    }
}

fn toggle_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_visible()? && !win.is_minimized()? {
            return win.close();
        }
        win.unminimize()?;
        win.show()?;
        return win.set_focus();
    }
    show_tab(app, "stats")
}

fn show_tab(app: &AppHandle, tab: &str) -> tauri::Result<()> {
    let win = if let Some(win) = app.get_webview_window("main") {
        win.eval(format!("location.replace('#{tab}')"))?;
        win.unminimize()?;
        win.show()?;
        win
    } else {
        let mut config = app
            .config()
            .app
            .windows
            .iter()
            .find(|config| config.label == "main")
            .ok_or(tauri::Error::WindowNotFound)?
            .clone();
        config.url = WebviewUrl::App(format!("/#{tab}").into());
        WebviewWindowBuilder::from_config(app, &config)?.build()?
    };
    win.set_focus()
}

fn show_log_window(app: &AppHandle) -> tauri::Result<()> {
    let win = if let Some(win) = app.get_webview_window("log") {
        win.unminimize()?;
        win.show()?;
        win
    } else {
        WebviewWindowBuilder::new(app, "log", WebviewUrl::App("/log".into()))
            .title("日志")
            .inner_size(820.0, 600.0)
            .build()?
    };
    win.set_focus()
}

pub(crate) fn create_tray(app: &App, settings: &AppSettings) -> tauri::Result<()> {
    let stats_item = MenuItem::with_id(app, "stats", "统计", true, None::<&str>)?;
    let log_item = MenuItem::with_id(app, "log", "日志", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &stats_item,
            &settings_item,
            &log_item,
            &separator,
            &quit_item,
        ],
    )?;

    let handle_menu = window_handler(app);
    let handle_click = handle_menu.clone();
    let _tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon(include_image!("./icons/icon.png"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("I am working")
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "stats" => handle_menu(WindowAction::ShowStats),
            "settings" => handle_menu(WindowAction::ShowSettings),
            "log" => handle_menu(WindowAction::ShowLog),
            "quit" => {
                let state = app.state::<Arc<Mutex<AppState>>>();
                if let Ok(mut state) = state.lock() {
                    let AppState { work_timer, db, .. } = &mut *state;
                    if let Err(err) = flush_pending_work(work_timer, db) {
                        eprintln!("failed to flush work stats before quit: {err}");
                    }
                }
                stop_sleep_inhibitor();
                app.exit(0);
            }
            // Tauri menu listeners are global and outlive the optional nosleep tray.
            id => handle_guard_menu_event(app, id),
        })
        .on_tray_icon_event(move |_tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                handle_click(WindowAction::Toggle);
            }
        })
        .build(app)?;
    if settings.nosleep_enabled {
        create_nosleep_tray(app.handle())?;
    }
    update_tray_title(app.handle());

    Ok(())
}
