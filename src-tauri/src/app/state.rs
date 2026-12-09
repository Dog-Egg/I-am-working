use rusqlite::Connection;

use crate::features::nosleep::state::NoSleepState;
use crate::features::work_timer::state::WorkTimerState;
use crate::features::work_timer::tray::TrayTitle;
use crate::settings::state::SettingsState;

/// Application-level state container.
///
/// Feature runtime data stays grouped by feature, while shared infrastructure
/// such as the database connection is owned at the application level.
pub(crate) struct AppState {
    pub(crate) work_timer: WorkTimerState,
    pub(crate) displayed_tray_title: Option<TrayTitle>,
    pub(crate) nosleep: NoSleepState,
    pub(crate) settings: SettingsState,
    pub(crate) db: Connection,
}

impl AppState {
    /// 用当前工时和设置计算托盘标题。若与上次成功写入的标题相同，返回 `None`。
    pub(crate) fn pending_tray_title(&self) -> Option<TrayTitle> {
        let title = TrayTitle::new(self.work_timer.today_work_seconds, &self.settings.settings);
        (self.displayed_tray_title != Some(title)).then_some(title)
    }
}
