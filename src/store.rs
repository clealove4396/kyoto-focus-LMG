//! Local JSON persistence in `%APPDATA%\KyotoFocusLMG\state.json`.

use crate::model::AppState;
use chrono::Local;
use std::fs;
use std::path::{Path, PathBuf};

/// Create `path` and any missing parents without relying on
/// `std::fs::create_dir_all`.
///
/// The GitHub-hosted Windows runner reproducibly crashed with
/// `STATUS_ACCESS_VIOLATION` inside `std::fs::create_dir_all` for a fresh
/// directory under `%TEMP%` whose path passed through the `RUNNER~1` 8.3
/// short-name component (see the CI debug log). Walking parents ourselves
/// with plain `is_dir` + `create_dir` avoids that code path and works the
/// same on every machine.
pub fn ensure_dir(path: &Path) -> std::io::Result<()> {
    if path.as_os_str().is_empty() || path.is_dir() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && parent != path {
            ensure_dir(parent)?;
        }
    }
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
        Err(e) => Err(e),
    }
}

/// Fresh, already-created scratch directory for tests.
///
/// It deliberately lives under the workspace `target` directory rather than
/// `%TEMP%`: on the GitHub Windows runner the temp path uses the `RUNNER~1`
/// short name, which triggered the crash described on [`ensure_dir`].
#[cfg(test)]
pub(crate) fn fresh_test_dir(name: &str) -> PathBuf {
    let base = std::env::current_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("target")
        .join("test-tmp");
    let dir = base.join(format!("{name}-{}", uuid::Uuid::new_v4()));
    ensure_dir(&dir).expect("create fresh test directory");
    dir
}

pub struct StateStore {
    pub data_dir: PathBuf,
    pub state_path: PathBuf,
}

impl StateStore {
    /// Default store in the current user's roaming application data folder.
    pub fn new() -> Self {
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::at(appdata.join("KyotoFocusLMG"), Some(appdata.join("TokyoFocusLMG")))
    }

    /// Store using an arbitrary data directory (used by tests).
    pub fn at(data_dir: PathBuf, legacy_dir: Option<PathBuf>) -> Self {
        let _ = ensure_dir(&data_dir);
        let state_path = data_dir.join("state.json");
        if let Some(legacy_dir) = legacy_dir {
            let legacy_state = legacy_dir.join("state.json");
            if !state_path.exists() && legacy_state.exists() {
                // Best-effort migration from the old product name.
                let _ = fs::copy(&legacy_state, &state_path);
            }
        }
        Self {
            data_dir,
            state_path,
        }
    }

    pub fn load(&self) -> AppState {
        if !self.state_path.exists() {
            return AppState::default();
        }
        match fs::read_to_string(&self.state_path) {
            Ok(json) => match serde_json::from_str::<serde_json::Value>(
                json.trim_start_matches('\u{feff}'),
            ) {
                Ok(mut value) => {
                    crate::model::canonicalize_state_json(&mut value);
                    match serde_json::from_value::<AppState>(value) {
                        Ok(mut state) => {
                            state.normalize();
                            state
                        }
                        Err(_) => {
                            self.backup_broken();
                            AppState::default()
                        }
                    }
                }
                Err(_) => {
                    self.backup_broken();
                    AppState::default()
                }
            },
            Err(_) => AppState::default(),
        }
    }

    fn backup_broken(&self) {
        let stamp = Local::now().format("%Y%m%d-%H%M%S");
        let backup = self.state_path.with_extension(format!("json.broken-{stamp}"));
        let _ = fs::copy(&self.state_path, backup);
    }

    pub fn save(&self, state: &mut AppState) -> std::io::Result<()> {
        eprintln!("[dbg] save: enter");
        state.normalize();
        eprintln!("[dbg] save: normalized");
        ensure_dir(&self.data_dir)?;
        eprintln!("[dbg] save: ensure_dir ok");
        let json = serde_json::to_string_pretty(state)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        eprintln!("[dbg] save: json len={}", json.len());
        let tmp_path = self.state_path.with_extension("json.tmp");
        eprintln!("[dbg] save: writing tmp={:?}", tmp_path);
        fs::write(&tmp_path, json)?;
        eprintln!("[dbg] save: tmp written");
        // `fs::rename` replaces an existing destination on Windows
        // (MoveFileEx with MOVEFILE_REPLACE_EXISTING).
        fs::rename(&tmp_path, &self.state_path)?;
        eprintln!("[dbg] save: renamed");
        Ok(())
    }

    pub fn try_save(&self, state: &mut AppState) -> bool {
        self.save(state).is_ok()
    }
}

impl Default for StateStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SessionOutcome;
    use chrono::Utc;
    use uuid::Uuid;

    fn temp_dir(name: &str) -> PathBuf {
        crate::store::fresh_test_dir(&format!("kyoto-focus-lmg-test-{name}"))
    }

    #[test]
    fn missing_state_gives_defaults() {
        let dir = temp_dir("missing");
        let store = StateStore::at(dir.clone(), None);
        let state = store.load();
        assert_eq!(state.version, 1);
        assert_eq!(state.settings.selected_tree_id, "somei_yoshino");
        assert_eq!(state.settings.selected_minutes, 25);
        assert!(state.settings.blacklist_enabled);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn round_trips_state_and_normalizes_clamps() {
        let dir = temp_dir("roundtrip");
        let store = StateStore::at(dir.clone(), None);
        let mut state = AppState::default();
        state.settings.selected_minutes = 900;
        state.settings.idle_interrupt_minutes = 999;
        state.settings.desktop_tree_left = Some(12.0);
        state.settings.desktop_tree_top = None;
        state.records.push(crate::model::FocusRecord {
            id: Uuid::new_v4(),
            tree_id: "ume".into(),
            goal_title: "write".into(),
            target_minutes: 25,
            elapsed_seconds: 1500,
            started_utc: Utc::now(),
            ended_utc: Utc::now(),
            outcome: SessionOutcome::Completed,
            reason: String::new(),
        });
        assert!(store.save(&mut state).is_ok());
        assert_eq!(state.settings.selected_minutes, 480);
        assert_eq!(state.settings.idle_interrupt_minutes, 240);

        let loaded = store.load();
        assert_eq!(loaded.settings.selected_minutes, 480);
        assert_eq!(loaded.settings.desktop_tree_left, Some(12.0));
        assert_eq!(loaded.settings.desktop_tree_top, None);
        assert_eq!(loaded.records.len(), 1);
        assert_eq!(loaded.records[0].outcome, SessionOutcome::Completed);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_state_is_backed_up_and_replaced_with_defaults() {
        let dir = temp_dir("corrupt");
        fs::write(dir.join("state.json"), "{ not json").unwrap();
        let store = StateStore::at(dir.clone(), None);
        let loaded = store.load();
        assert_eq!(loaded.records.len(), 0);
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".broken-"))
            .collect();
        assert_eq!(backups.len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn unset_desktop_position_is_omitted_so_csharp_can_still_read_state() {
        let dir = temp_dir("omit-pos");
        let store = StateStore::at(dir.clone(), None);
        let mut state = AppState::default();
        state.settings.blacklist.push("steam.exe".into());
        store.save(&mut state).unwrap();
        let text = fs::read_to_string(dir.join("state.json")).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        let settings = doc.get("Settings").unwrap();
        assert!(settings.get("DesktopTreeLeft").is_none());
        assert!(settings.get("DesktopTreeTop").is_none());
        let reloaded = store.load();
        assert_eq!(reloaded.settings.desktop_tree_left, None);
        assert_eq!(reloaded.settings.blacklist, vec!["steam.exe".to_string()]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn accepts_case_insensitive_names_nulls_and_missing_member_fields() {
        let dir = temp_dir("lenient");
        let json = r#"{
            "version": 1,
            "settings": {
                "selectedTreeId": "ume",
                "selectedminutes": 45,
                "goaltitle": "write",
                "showDesktopTree": true,
                "desktopTreeTopmost": false,
                "blacklistEnabled": true,
                "blacklist": null
            },
            "activeSession": null,
            "records": [
                { "treeId": "ume", "goalTitle": "first", "elapsedSeconds": 1500, "outcome": "Completed" },
                null
            ]
        }"#;
        fs::write(dir.join("state.json"), json).unwrap();
        let store = StateStore::at(dir.clone(), None);
        let state = store.load();
        assert_eq!(state.settings.selected_tree_id, "ume");
        assert_eq!(state.settings.selected_minutes, 45);
        assert!(state.settings.blacklist.is_empty());
        assert!(state.settings.show_desktop_tree);
        assert!(!state.settings.desktop_tree_topmost);
        // The null record entry is dropped rather than failing the whole state.
        assert_eq!(state.records.len(), 1);
        assert_eq!(state.records[0].tree_id, "ume");
        assert_eq!(state.records[0].elapsed_minutes(), 25);
        assert_eq!(state.records[0].outcome, SessionOutcome::Completed);
        // No broken backup should have been created for a readable document.
        let backups = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".broken-"))
            .count();
        assert_eq!(backups, 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn null_containers_fall_back_to_defaults() {
        let dir = temp_dir("null-containers");
        fs::write(
            dir.join("state.json"),
            r#"{"Version":1,"Settings":null,"ActiveSession":null,"Records":null}"#,
        )
        .unwrap();
        let store = StateStore::at(dir.clone(), None);
        let state = store.load();
        assert_eq!(state.settings.selected_tree_id, "somei_yoshino");
        assert_eq!(state.settings.selected_minutes, 25);
        assert!(state.records.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn migrates_legacy_state_when_missing() {
        let legacy = temp_dir("legacy-old");
        let dir = temp_dir("legacy-new");
        let mut old = AppState::default();
        old.settings.selected_tree_id = "ichou".into();
        fs::write(
            legacy.join("state.json"),
            serde_json::to_string(&old).unwrap(),
        )
        .unwrap();
        let store = StateStore::at(dir.clone(), Some(legacy.clone()));
        let loaded = store.load();
        assert_eq!(loaded.settings.selected_tree_id, "ichou");
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(legacy);
    }
}
