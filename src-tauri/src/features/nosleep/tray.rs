use std::sync::{Arc, Mutex};

use tauri::{
    include_image,
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};

use crate::app::state::AppState;
use crate::features::nosleep::operation::{update_guard, GuardAction, GuardUpdateError};

const TRAY_ID: &str = "nosleep-status";
const CLEAR_ONE_PREFIX: &str = "guard-clear-one:";
const CLEAR_ALL_ID: &str = "guard-clear-all";

fn tray_menu(app: &AppHandle, active_guards: &[(String, u32)]) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;

    if active_guards.is_empty() {
        let empty_item =
            MenuItem::with_id(app, "guard-empty", "暂无防休眠守护", false, None::<&str>)?;
        menu.append(&empty_item)?;
        return Ok(menu);
    }

    let title_item = MenuItem::with_id(app, "guard-title", "防休眠守护", false, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    menu.append(&title_item)?;
    menu.append(&separator)?;

    for (index, (guard, count)) in active_guards.iter().enumerate() {
        let clear = MenuItem::with_id(
            app,
            format!("{CLEAR_ONE_PREFIX}{guard}"),
            "清除",
            true,
            None::<&str>,
        )?;
        let submenu = Submenu::with_id_and_items(
            app,
            format!("guard-active-{index}"),
            format!("{guard}  x{count}"),
            true,
            &[&clear],
        )?;
        menu.append(&submenu)?;
    }

    if active_guards.len() > 1 {
        let footer_separator = PredefinedMenuItem::separator(app)?;
        let clear_all = MenuItem::with_id(app, CLEAR_ALL_ID, "全部清除", true, None::<&str>)?;
        menu.append(&footer_separator)?;
        menu.append(&clear_all)?;
    }

    Ok(menu)
}

fn update_icon(app: &AppHandle, has_active_guards: bool) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let icon = if has_active_guards {
            include_image!("./icons/nosleep-on.png")
        } else {
            include_image!("./icons/nosleep-off.png")
        };

        if let Err(error) = tray.set_icon_with_as_template(Some(icon), true) {
            eprintln!("failed to update nosleep tray icon: {error}");
        }
    }
}

fn guard_menu_action(event_id: &str) -> Option<GuardAction<'_>> {
    match event_id {
        CLEAR_ALL_ID => Some(GuardAction::ClearAll),
        id => id.strip_prefix(CLEAR_ONE_PREFIX).map(GuardAction::Clear),
    }
}

pub(crate) fn handle_guard_menu_event(app: &AppHandle, event_id: &str) {
    let Some(action) = guard_menu_action(event_id) else {
        return;
    };
    let state = app.state::<Arc<Mutex<AppState>>>();
    if let Err(GuardUpdateError::StateUnavailable) = update_guard(app, state.inner(), action) {
        eprintln!("failed to lock app state for nosleep tray action");
    }
}

pub(crate) fn update_nosleep_tray(app: &AppHandle, active_guards: &[(String, u32)]) {
    update_icon(app, !active_guards.is_empty());

    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };

    match tray_menu(app, active_guards) {
        Ok(menu) => {
            if let Err(error) = tray.set_menu(Some(menu)) {
                eprintln!("failed to update nosleep tray menu: {error}");
            }
        }
        Err(error) => eprintln!("failed to build nosleep tray menu: {error}"),
    }
}

pub(crate) fn create_nosleep_tray(app: &AppHandle) -> tauri::Result<()> {
    if app.tray_by_id(TRAY_ID).is_some() {
        return Ok(());
    }

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(include_image!("./icons/nosleep-off.png"))
        .icon_as_template(true)
        .menu(&tray_menu(app, &[])?)
        .build(app)?;
    Ok(())
}

pub(crate) fn remove_nosleep_tray(app: &AppHandle) {
    app.remove_tray_by_id(TRAY_ID);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_a_guard_named_all_preserves_other_guards() {
        use crate::features::nosleep::state::ActiveGuards;

        let mut guards = ActiveGuards::from([("all".into(), 2), ("other".into(), 1)]);
        guard_menu_action(&format!("{CLEAR_ONE_PREFIX}all"))
            .unwrap()
            .apply(true, &mut guards, || unreachable!())
            .unwrap();
        assert_eq!(guards, ActiveGuards::from([("other".into(), 1)]));
        guard_menu_action(CLEAR_ALL_ID)
            .unwrap()
            .apply(true, &mut guards, || unreachable!())
            .unwrap();
        assert!(guards.is_empty());
        assert!(guard_menu_action("stats").is_none());
    }
}
