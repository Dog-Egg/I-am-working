use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Manager};

use crate::app::state::AppState;
use crate::app::tray::TRAY_ID;
use crate::settings::models::{AppSettings, TrayTimeFormat};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TrayTitle {
    Hidden,
    Minutes(u64),
    Seconds(u64),
}

impl TrayTitle {
    pub(crate) fn new(today_work_seconds: u64, settings: &AppSettings) -> Self {
        if !settings.show_tray_time {
            return Self::Hidden;
        }

        match settings.tray_time_format {
            TrayTimeFormat::HhMmSs => Self::Seconds(today_work_seconds),
            TrayTimeFormat::HhMm => Self::Minutes(today_work_seconds / 60),
        }
    }

    fn text(self) -> String {
        match self {
            Self::Hidden => String::new(),
            Self::Minutes(minutes) => format_hours_minutes(minutes),
            Self::Seconds(seconds) => format_hours_minutes_seconds(seconds),
        }
    }
}

fn format_hours_minutes(total_minutes: u64) -> String {
    let hours = total_minutes / 60;
    let minutes = total_minutes % 60;

    if hours > 0 {
        if minutes > 0 {
            format!("{hours}时{minutes}分")
        } else {
            format!("{hours}时")
        }
    } else {
        format!("{minutes}分")
    }
}

fn format_hours_minutes_seconds(total_seconds: u64) -> String {
    let hours = total_seconds / 3_600;
    let minutes = (total_seconds % 3_600) / 60;
    let seconds = total_seconds % 60;

    if hours > 0 {
        format!("{hours}时{minutes}分{seconds}秒")
    } else if minutes > 0 {
        format!("{minutes}分{seconds}秒")
    } else {
        format!("{seconds}秒")
    }
}

pub(crate) fn update_tray_title(app: &AppHandle) {
    let state = app.state::<Arc<Mutex<AppState>>>();
    if state.lock().unwrap().pending_tray_title().is_none() {
        return;
    }

    let state = state.inner().clone();
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        // Settings or the work total may change before the main thread runs this update.
        let pending = state.lock().unwrap().pending_tray_title();
        let Some(title) = pending else {
            return;
        };
        if let Some(tray) = handle.tray_by_id(TRAY_ID) {
            match tray.set_title(Some(title.text())) {
                Ok(()) => state.lock().unwrap().displayed_tray_title = Some(title),
                Err(error) => eprintln!("failed to update tray title: {error}"),
            }
        }
    }) {
        eprintln!("failed to schedule tray title update: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::storage::default_settings;

    #[test]
    fn format_hours_minutes_uses_chinese_units_and_omits_seconds() {
        let settings = default_settings();
        assert_eq!(TrayTitle::new(0, &settings).text(), "0分");
        assert_eq!(TrayTitle::new(59, &settings).text(), "0分");
        assert_eq!(TrayTitle::new(60, &settings).text(), "1分");
        assert_eq!(
            TrayTitle::new(3_600 + 59 * 60 + 59, &settings).text(),
            "1时59分"
        );
        assert_eq!(TrayTitle::new(100 * 3_600, &settings).text(), "100时");
    }

    #[test]
    fn tray_title_respects_visibility_and_format() {
        let mut settings = default_settings();
        let minute = TrayTitle::new(3_661, &settings);
        assert_eq!(minute.text(), "1时1分");
        assert_eq!(minute, TrayTitle::new(3_719, &settings));
        assert_ne!(minute, TrayTitle::new(3_720, &settings));
        assert_ne!(minute, TrayTitle::new(0, &settings));

        settings.tray_time_format = TrayTimeFormat::HhMmSs;
        let second = TrayTitle::new(3_661, &settings);
        assert_eq!(second.text(), "1时1分1秒");
        assert_ne!(second, TrayTitle::new(3_662, &settings));

        settings.show_tray_time = false;
        let hidden = TrayTitle::new(3_661, &settings);
        assert_eq!(hidden.text(), "");
        assert_eq!(hidden, TrayTitle::new(0, &settings));
    }
}
