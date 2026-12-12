use std::sync::{Arc, Mutex};

use tauri::AppHandle;

use crate::app::state::AppState;
use crate::features::nosleep::inhibitor::{start_sleep_inhibitor, stop_sleep_inhibitor};
use crate::features::nosleep::state::{adjust_guard_count, sorted_active_guards, ActiveGuards};
use crate::features::nosleep::tray::update_nosleep_tray;

#[derive(Debug)]
pub(crate) enum GuardUpdateError {
    Disabled,
    StateUnavailable,
    StartFailed(String),
}

pub(crate) enum GuardAction<'a> {
    Adjust { name: &'a str, active: bool },
    Clear(&'a str),
    ClearAll,
}

impl GuardAction<'_> {
    pub(super) fn apply(
        self,
        enabled: bool,
        guards: &mut ActiveGuards,
        start: impl FnOnce() -> Result<(), String>,
    ) -> Result<bool, GuardUpdateError> {
        if !enabled {
            return match self {
                Self::Adjust { active: true, .. } => Err(GuardUpdateError::Disabled),
                _ => Ok(false),
            };
        }

        match self {
            Self::Adjust { name, active } => {
                // Acquire the OS assertion before recording the first guard.
                if active && guards.is_empty() {
                    start().map_err(GuardUpdateError::StartFailed)?;
                }
                Ok(adjust_guard_count(guards, name, active))
            }
            Self::Clear(name) => Ok(guards.remove(name.trim()).is_some()),
            Self::ClearAll => {
                let changed = !guards.is_empty();
                guards.clear();
                Ok(changed)
            }
        }
    }
}

pub(crate) fn update_guard(
    app: &AppHandle,
    state: &Arc<Mutex<AppState>>,
    action: GuardAction<'_>,
) -> Result<(), GuardUpdateError> {
    {
        let mut state = state
            .lock()
            .map_err(|_| GuardUpdateError::StateUnavailable)?;
        if !action.apply(
            state.settings.settings.nosleep_enabled,
            &mut state.nosleep.active_guards,
            start_sleep_inhibitor,
        )? {
            return Ok(());
        }
        if state.nosleep.active_guards.is_empty() {
            stop_sleep_inhibitor();
        }
    }

    // Never wait for the UI while holding AppState. A later request may already
    // have changed the guards by the time the main thread runs this callback.
    let state = Arc::clone(state);
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        let guards = {
            let Ok(state) = state.lock() else {
                eprintln!("failed to read guards for nosleep tray");
                return;
            };
            if !state.settings.settings.nosleep_enabled {
                return;
            }
            sorted_active_guards(&state.nosleep.active_guards)
        };
        update_nosleep_tray(&handle, &guards);
    }) {
        eprintln!("failed to schedule nosleep tray update: {error}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_start_leaves_no_guard_and_allows_retry() {
        let mut guards = ActiveGuards::new();
        let on = || GuardAction::Adjust {
            name: "job",
            active: true,
        };
        let result = on().apply(true, &mut guards, || Err("denied".into()));
        assert!(matches!(result, Err(GuardUpdateError::StartFailed(reason)) if reason == "denied"));
        assert!(guards.is_empty());

        assert!(on().apply(true, &mut guards, || Ok(())).unwrap());
        assert_eq!(guards["job"], 1);
        assert!(on()
            .apply(true, &mut guards, || panic!("already active"))
            .unwrap());
        assert_eq!(guards["job"], 2);
    }

    #[test]
    fn clear_removes_all_references_and_skips_repeated_cleanup() {
        let mut guards = ActiveGuards::from([("a".into(), 2), ("b".into(), 1)]);
        assert!(GuardAction::Clear(" a ")
            .apply(true, &mut guards, || unreachable!())
            .unwrap());
        assert_eq!(guards, ActiveGuards::from([("b".into(), 1)]));
        assert!(!GuardAction::Clear("a")
            .apply(true, &mut guards, || unreachable!())
            .unwrap());
        assert!(GuardAction::ClearAll
            .apply(true, &mut guards, || unreachable!())
            .unwrap());
        assert!(guards.is_empty());
        assert!(!GuardAction::ClearAll
            .apply(true, &mut guards, || unreachable!())
            .unwrap());
    }
}
