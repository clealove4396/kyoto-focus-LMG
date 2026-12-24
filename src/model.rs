//! Data model for Kyoto Focus LMG.
//!
//! The on-disk JSON schema is kept compatible with the original C# version
//! (`%APPDATA%\KyotoFocusLMG\state.json`), including PascalCase property
//! names and string enum values.

use chrono::{DateTime, Datelike, Local, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SessionOutcome {
    #[default]
    Completed,
    Interrupted,
    Abandoned,
}

/// Serde helper: treat an explicit JSON `null` as the type's default value,
/// matching the C# `StateStore.Normalize` (`??=`) behaviour.
fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Like `null_as_default`, but also tolerates a list containing null entries
/// (hand-edited files) by dropping them instead of failing the whole state.
fn records_or_default<'de, D>(deserializer: D) -> Result<Vec<FocusRecord>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let items = Option::<Vec<Option<FocusRecord>>>::deserialize(deserializer)?;
    Ok(items.unwrap_or_default().into_iter().flatten().collect())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppSettings {
    pub selected_tree_id: String,
    pub selected_minutes: i32,
    pub goal_title: String,
    pub show_desktop_tree: bool,
    pub desktop_tree_topmost: bool,
    /// `None` when the window has never been positioned (the C# app used NaN).
    /// Omitted on disk so the original C# reader (which expects a number)
    /// keeps its own NaN default and can still read the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_tree_left: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_tree_top: Option<f64>,
    pub idle_interrupt_minutes: i32,
    pub blacklist_enabled: bool,
    #[serde(deserialize_with = "null_as_default")]
    pub blacklist: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            selected_tree_id: "somei_yoshino".to_string(),
            selected_minutes: 25,
            goal_title: String::new(),
            show_desktop_tree: false,
            desktop_tree_topmost: true,
            desktop_tree_left: None,
            desktop_tree_top: None,
            idle_interrupt_minutes: 15,
            blacklist_enabled: true,
            blacklist: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ActiveSession {
    pub id: Uuid,
    pub tree_id: String,
    pub goal_title: String,
    pub target_minutes: i32,
    pub started_utc: DateTime<Utc>,
    pub last_heartbeat_utc: DateTime<Utc>,
}

impl Default for ActiveSession {
    fn default() -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            tree_id: String::new(),
            goal_title: String::new(),
            target_minutes: 0,
            started_utc: now,
            last_heartbeat_utc: now,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct FocusRecord {
    pub id: Uuid,
    pub tree_id: String,
    pub goal_title: String,
    pub target_minutes: i32,
    pub elapsed_seconds: i64,
    pub started_utc: DateTime<Utc>,
    pub ended_utc: DateTime<Utc>,
    pub outcome: SessionOutcome,
    pub reason: String,
}

impl Default for FocusRecord {
    fn default() -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            tree_id: String::new(),
            goal_title: String::new(),
            target_minutes: 0,
            elapsed_seconds: 0,
            started_utc: now,
            ended_utc: now,
            outcome: SessionOutcome::Completed,
            reason: String::new(),
        }
    }
}

impl FocusRecord {
    pub fn is_completed(&self) -> bool {
        self.outcome == SessionOutcome::Completed
    }

    /// Rounded minutes, matching the original view model (`Math.Round`, which
    /// is banker's rounding in .NET: 2.5 -> 2, 3.5 -> 4).
    pub fn elapsed_minutes(&self) -> i64 {
        ((self.elapsed_seconds as f64) / 60.0)
            .round_ties_even()
            .max(0.0) as i64
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppState {
    pub version: u32,
    #[serde(deserialize_with = "null_as_default")]
    pub settings: AppSettings,
    #[serde(default)]
    pub active_session: Option<ActiveSession>,
    #[serde(deserialize_with = "records_or_default")]
    pub records: Vec<FocusRecord>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            version: 1,
            settings: AppSettings::default(),
            active_session: None,
            records: Vec::new(),
        }
    }
}

impl AppState {
    /// Clamp and repair loaded state. Mirrors `StateStore.Normalize`.
    pub fn normalize(&mut self) {
        self.settings.selected_minutes = self.settings.selected_minutes.clamp(5, 480);
        self.settings.idle_interrupt_minutes = self.settings.idle_interrupt_minutes.clamp(0, 240);
        // Defensive: drop entries that are empty after trimming.
        self.settings.blacklist.retain(|item| !item.trim().is_empty());
    }

    pub fn completed_count(&self) -> usize {
        self.records.iter().filter(|r| r.is_completed()).count()
    }

    pub fn completed_minutes(&self) -> i64 {
        self.records
            .iter()
            .filter(|r| r.is_completed())
            .map(|r| r.elapsed_seconds)
            .sum::<i64>()
            / 60
    }

    /// Number of distinct tree species that have at least one completed session.
    pub fn collected_tree_count(&self) -> usize {
        let set: HashSet<String> = self
            .records
            .iter()
            .filter(|r| r.is_completed())
            .map(|r| r.tree_id.to_lowercase())
            .collect();
        set.len()
    }

    /// Minutes focused today (local time), across all outcomes.
    pub fn today_minutes(&self) -> i64 {
        let today = Local::now().date_naive();
        self.records
            .iter()
            .filter(|r| r.ended_utc.with_timezone(&Local).date_naive() == today)
            .map(|r| r.elapsed_seconds)
            .sum::<i64>()
            / 60
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeSpecies {
    pub id: String,
    pub name_jp: String,
    pub kana: String,
    pub name_zh: String,
    pub scientific: String,
    pub tier: i32,
    pub season: String,
    pub habitat: String,
    pub accent: String,
    pub description: String,
    pub visual: String,
}

impl TreeSpecies {
    pub fn tier_kind(&self) -> i32 {
        self.tier.clamp(0, 3)
    }

    pub fn tier_label(&self) -> &'static str {
        match self.tier_kind() {
            0 => "常木",
            1 => "良木",
            2 => "名木",
            _ => "神木",
        }
    }

    pub fn tier_japanese(&self) -> &'static str {
        match self.tier_kind() {
            0 => "常の木",
            1 => "良き木",
            2 => "名木",
            _ => "神木",
        }
    }

    pub fn minimum_minutes(&self) -> i32 {
        match self.tier_kind() {
            0 => 15,
            1 => 30,
            2 => 60,
            _ => 120,
        }
    }

    pub fn minimum_label(&self) -> String {
        format!("目标至少 {} 分钟", self.minimum_minutes())
    }

    pub fn tree_image_path(&self) -> String {
        format!("generated/trees/{}.png", self.id)
    }

    /// Group the species into one of six growth silhouettes based on the
    /// art-direction prompt, exactly like the original `GrowthGroup` property.
    pub fn growth_group(&self) -> &'static str {
        let visual = self.visual.to_lowercase();
        let contains_any = |needles: &[&str]| needles.iter().any(|n| visual.contains(n));
        if contains_any(&["cedar", "cypress", "pine", "fir", "hemlock", "yew"]) {
            "conifer"
        } else if contains_any(&["evergreen", "glossy dark green"]) {
            "evergreen"
        } else if contains_any(&["crimson", "scarlet", "red-orange"]) {
            "red"
        } else if contains_any(&[
            "golden autumn",
            "golden yellow fan",
            "golden fan-shaped",
            "golden yellow leaves",
            "yellow brown autumn",
        ]) {
            "gold"
        } else if contains_any(&["blossom", "flowers", "flower spikes", "pink bloom"]) {
            "blossom"
        } else {
            "green"
        }
    }

    pub fn sapling_image_path(&self) -> String {
        format!("generated/growth/sapling_{}.png", self.growth_group())
    }

    pub fn medium_image_path(&self) -> String {
        format!("generated/growth/medium_{}.png", self.growth_group())
    }

    /// Image to show for a given progress in `0.0..=1.0`.
    pub fn stage_image_path(&self, progress: f64) -> String {
        if progress >= 0.78 {
            self.tree_image_path()
        } else if progress >= 0.38 {
            self.medium_image_path()
        } else {
            self.sapling_image_path()
        }
    }
}

/// Canonicalize the property names of a parsed state document so that
/// case-insensitive matches (as accepted by System.Text.Json's
/// `PropertyNameCaseInsensitive = true`) deserialize into the right fields.
/// Unknown properties are left untouched and ignored by serde.
pub fn canonicalize_state_json(value: &mut serde_json::Value) {
    fn canonicalize_keys(
        obj: &mut serde_json::Map<String, serde_json::Value>,
        canonical: &[&str],
    ) {
        let keys: Vec<String> = obj.keys().cloned().collect();
        for key in keys {
            if let Some(canon) = canonical.iter().find(|c| c.eq_ignore_ascii_case(&key)) {
                if *canon != key {
                    if let Some(v) = obj.remove(&key) {
                        obj.insert((*canon).to_string(), v);
                    }
                }
            }
        }
    }

    let Some(root) = value.as_object_mut() else {
        return;
    };
    canonicalize_keys(root, &["Version", "Settings", "ActiveSession", "Records"]);
    if let Some(settings) = root.get_mut("Settings").and_then(|v| v.as_object_mut()) {
        canonicalize_keys(
            settings,
            &[
                "SelectedTreeId",
                "SelectedMinutes",
                "GoalTitle",
                "ShowDesktopTree",
                "DesktopTreeTopmost",
                "DesktopTreeLeft",
                "DesktopTreeTop",
                "IdleInterruptMinutes",
                "BlacklistEnabled",
                "Blacklist",
            ],
        );
    }
    if let Some(active) = root.get_mut("ActiveSession").and_then(|v| v.as_object_mut()) {
        canonicalize_keys(
            active,
            &[
                "Id",
                "TreeId",
                "GoalTitle",
                "TargetMinutes",
                "StartedUtc",
                "LastHeartbeatUtc",
            ],
        );
    }
    if let Some(records) = root.get_mut("Records").and_then(|v| v.as_array_mut()) {
        for record in records {
            if let Some(obj) = record.as_object_mut() {
                canonicalize_keys(
                    obj,
                    &[
                        "Id",
                        "TreeId",
                        "GoalTitle",
                        "TargetMinutes",
                        "ElapsedSeconds",
                        "StartedUtc",
                        "EndedUtc",
                        "Outcome",
                        "Reason",
                    ],
                );
            }
        }
    }
}

pub fn stage_label(progress: f64) -> &'static str {
    if progress < 0.38 {
        "树苗"
    } else if progress < 0.78 {
        "中树"
    } else {
        "成树"
    }
}

pub fn stage_japanese(progress: f64) -> &'static str {
    if progress < 0.38 {
        "若木"
    } else if progress < 0.78 {
        "中木"
    } else {
        "成樹"
    }
}

/// `mm:ss`, or `hh:mm:ss` once at least an hour remains/elapsed.
pub fn format_seconds(seconds: i64) -> String {
    let s = seconds.max(0);
    let hours = s / 3600;
    let minutes = (s % 3600) / 60;
    let secs = s % 60;
    if hours >= 1 {
        format!("{hours:02}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

/// Today's label in the original format, e.g. `12月24日  ·  木`.
pub fn today_label() -> String {
    let now = Local::now();
    let week = ["日", "月", "火", "水", "木", "金", "土"]
        [now.weekday().num_days_from_sunday() as usize];
    format!("{}  ·  {}", now.format("%m月%d日"), week)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_seconds() {
        assert_eq!(format_seconds(0), "00:00");
        assert_eq!(format_seconds(59), "00:59");
        assert_eq!(format_seconds(60), "01:00");
        assert_eq!(format_seconds(3600), "01:00:00");
        assert_eq!(format_seconds(3661), "01:01:01");
        assert_eq!(format_seconds(-5), "00:00");
    }

    #[test]
    fn elapsed_minutes_uses_bankers_rounding_like_dotnet() {
        let base = FocusRecord {
            elapsed_seconds: 0,
            ..FocusRecord::default()
        };
        let mut rec = base.clone();
        rec.elapsed_seconds = 29;
        assert_eq!(rec.elapsed_minutes(), 0);
        rec.elapsed_seconds = 90; // 1.5 -> 2
        assert_eq!(rec.elapsed_minutes(), 2);
        rec.elapsed_seconds = 150; // 2.5 -> 2 (ties to even)
        assert_eq!(rec.elapsed_minutes(), 2);
        rec.elapsed_seconds = 210; // 3.5 -> 4
        assert_eq!(rec.elapsed_minutes(), 4);
        rec.elapsed_seconds = 270; // 4.5 -> 4
        assert_eq!(rec.elapsed_minutes(), 4);
    }

    #[test]
    fn tree_tiers() {
        let mut tree: TreeSpecies = serde_json::from_str(
            r##"{"id":"x","nameJp":"x","kana":"","nameZh":"","scientific":"","tier":9,"season":"","habitat":"","accent":"#000000","description":"","visual":""}"##,
        )
        .unwrap();
        assert_eq!(tree.tier_kind(), 3);
        assert_eq!(tree.minimum_minutes(), 120);
        assert_eq!(tree.tier_label(), "神木");
        tree.tier = -3;
        assert_eq!(tree.minimum_minutes(), 15);
        assert_eq!(tree.tier_label(), "常木");
    }

    #[test]
    fn growth_groups_follow_visual_prompt() {
        let mut tree: TreeSpecies = serde_json::from_str(
            r##"{"id":"x","nameJp":"x","kana":"","nameZh":"","scientific":"","tier":0,"season":"","habitat":"","accent":"#000000","description":"","visual":""}"##,
        )
        .unwrap();
        tree.visual = "a tall pine tree".into();
        assert_eq!(tree.growth_group(), "conifer");
        tree.visual = "glossy dark green leaves".into();
        assert_eq!(tree.growth_group(), "evergreen");
        tree.visual = "crimson autumn leaves".into();
        assert_eq!(tree.growth_group(), "red");
        tree.visual = "golden yellow fan-shaped leaves".into();
        assert_eq!(tree.growth_group(), "gold");
        tree.visual = "pale pink blossom canopy".into();
        assert_eq!(tree.growth_group(), "blossom");
        tree.visual = "a generic broadleaf tree".into();
        assert_eq!(tree.growth_group(), "green");
    }
}
