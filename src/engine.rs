//! Focus session engine: start/tick/abandon/resume and interruption rules.
//!
//! The engine is UI-agnostic: callers pass the current UTC time and a
//! [`FocusPlatform`] implementation, which makes the timing rules unit
//! testable.

use crate::model::{ActiveSession, AppState, FocusRecord, SessionOutcome};
use crate::platform::{normalize_process_name, process_name_eq};
use crate::store::StateStore;
use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

pub trait FocusPlatform {
    fn foreground_process(&mut self) -> Option<String>;
    fn idle_milliseconds(&self) -> u64;
    /// Returns true once if the machine has resumed from sleep since the last
    /// call. The Windows implementation is fed by WM_POWERBROADCAST events on
    /// a dedicated hidden window; other platforms/tests may leave it false.
    fn take_power_resume(&mut self) -> bool {
        false
    }
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    Tick {
        elapsed_seconds: i64,
        remaining_seconds: i64,
        progress: f64,
    },
    Ended(FocusRecord),
}

pub struct FocusEngine {
    /// Wall-clock time of the last one-second processing step.
    pub last_tick_utc: DateTime<Utc>,
    /// Wall-clock time of the last persisted heartbeat.
    pub last_saved_heartbeat_utc: DateTime<Utc>,
    /// Throttles UI frames to roughly one processing step per second.
    last_processed_utc: DateTime<Utc>,
}

impl Default for FocusEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl FocusEngine {
    pub fn new() -> Self {
        let now = Utc::now();
        Self {
            last_tick_utc: now,
            last_saved_heartbeat_utc: now,
            last_processed_utc: now,
        }
    }

    fn tick_event(&self, state: &AppState, now: DateTime<Utc>) -> Option<EngineEvent> {
        let session = state.active_session.as_ref()?;
        let elapsed = (now - session.started_utc).num_seconds().max(0);
        let target = (session.target_minutes.max(1) as i64) * 60;
        Some(EngineEvent::Tick {
            elapsed_seconds: elapsed,
            remaining_seconds: (target - elapsed).max(0),
            progress: (elapsed as f64 / target as f64).clamp(0.0, 1.0),
        })
    }

    /// Restore a session that was still active when the app last exited.
    /// Sessions whose heartbeat is older than 90 seconds are interrupted.
    pub fn resume_if_possible(
        &mut self,
        state: &mut AppState,
        store: &StateStore,
        now: DateTime<Utc>,
    ) -> Vec<EngineEvent> {
        let Some(session) = state.active_session.as_ref() else {
            return Vec::new();
        };
        if now - session.last_heartbeat_utc > Duration::seconds(90) {
            let record = self.end_session(
                state,
                store,
                SessionOutcome::Interrupted,
                "程序关闭或电脑休眠超过 90 秒，本次专注被中断。".to_string(),
                now,
            );
            return vec![EngineEvent::Ended(record)];
        }
        self.last_tick_utc = now;
        self.last_processed_utc = now;
        self.last_saved_heartbeat_utc = now;
        self.tick_event(state, now).into_iter().collect()
    }

    pub fn start(
        &mut self,
        state: &mut AppState,
        store: &StateStore,
        tree_id: &str,
        goal_title: &str,
        target_minutes: i32,
        now: DateTime<Utc>,
    ) -> Option<Vec<EngineEvent>> {
        if state.active_session.is_some() {
            return None;
        }
        let trimmed = goal_title.trim();
        let display_title = if trimmed.is_empty() {
            "一段安静的时间"
        } else {
            trimmed
        };
        let clamped_target = target_minutes.clamp(1, 480);
        state.active_session = Some(ActiveSession {
            id: Uuid::new_v4(),
            tree_id: tree_id.to_string(),
            goal_title: display_title.to_string(),
            target_minutes: clamped_target,
            started_utc: now,
            last_heartbeat_utc: now,
        });
        state.settings.selected_tree_id = tree_id.to_string();
        state.settings.selected_minutes = clamped_target.clamp(5, 480);
        state.settings.goal_title = trimmed.to_string();
        self.last_tick_utc = now;
        self.last_processed_utc = now;
        self.last_saved_heartbeat_utc = now;
        store.try_save(state);
        Some(self.tick_event(state, now).into_iter().collect())
    }

    pub fn abandon(
        &mut self,
        state: &mut AppState,
        store: &StateStore,
        now: DateTime<Utc>,
    ) -> Option<FocusRecord> {
        if state.active_session.is_none() {
            return None;
        }
        Some(self.end_session(
            state,
            store,
            SessionOutcome::Abandoned,
            "主动结束了本次专注。".to_string(),
            now,
        ))
    }

    pub fn interrupt_for_exit(
        &mut self,
        state: &mut AppState,
        store: &StateStore,
        now: DateTime<Utc>,
    ) -> Option<FocusRecord> {
        if state.active_session.is_none() {
            return None;
        }
        Some(self.end_session(
            state,
            store,
            SessionOutcome::Interrupted,
            "专注尚未完成时退出了程序。".to_string(),
            now,
        ))
    }

    /// One processing step. UI may call this every frame; it self-throttles
    /// to roughly once per second.
    pub fn tick(
        &mut self,
        state: &mut AppState,
        store: &StateStore,
        platform: &mut dyn FocusPlatform,
        now: DateTime<Utc>,
    ) -> Vec<EngineEvent> {
        if state.active_session.is_none() {
            // Drain any stale resume event while no session is running so it
            // cannot interrupt a session started later.
            let _ = platform.take_power_resume();
            return Vec::new();
        }
        // Throttle against the wall clock, but never let a backward clock
        // adjustment (making the delta negative) stall processing.
        let since_processed_ms = (now - self.last_processed_utc).num_milliseconds();
        if since_processed_ms >= 0 && since_processed_ms < 900 {
            return Vec::new();
        }
        eprintln!("[dbg] tick processing since_processed_ms={since_processed_ms}");

        // Authoritative suspend/resume notification from WM_POWERBROADCAST:
        // the original app interrupted on every system resume.
        if platform.take_power_resume() {
            let record = self.end_session(
                state,
                store,
                SessionOutcome::Interrupted,
                "电脑在专注期间进入休眠，本次专注被中断。".to_string(),
                now,
            );
            return vec![EngineEvent::Ended(record)];
        }

        let seconds_since_tick =
            (now - self.last_tick_utc).num_milliseconds() as f64 / 1000.0;
        self.last_processed_utc = now;
        self.last_tick_utc = now;

        // Fallback when no power broadcast was observed (e.g. process frozen):
        // a long gap between steps means the machine slept or was suspended.
        if seconds_since_tick > 20.0 {
            let record = self.end_session(
                state,
                store,
                SessionOutcome::Interrupted,
                "检测到电脑休眠或程序长时间暂停，本次专注被中断。".to_string(),
                now,
            );
            return vec![EngineEvent::Ended(record)];
        }

        let (elapsed, target_seconds) = {
            let session = state.active_session.as_ref().expect("checked above");
            let elapsed = (now - session.started_utc).num_seconds().max(0);
            let target = (session.target_minutes.max(1) as i64) * 60;
            (elapsed, target)
        };

        if elapsed >= target_seconds {
            let record = self.end_session(
                state,
                store,
                SessionOutcome::Completed,
                String::new(),
                now,
            );
            return vec![EngineEvent::Ended(record)];
        }

        if state.settings.blacklist_enabled {
            eprintln!("[dbg] tick foreground begin");
            if let Some(foreground) = platform.foreground_process() {
                eprintln!("[dbg] tick foreground done {foreground}");
                if state
                    .settings
                    .blacklist
                    .iter()
                    .any(|item| process_name_eq(item, &foreground))
                {
                    let name = normalize_process_name(&foreground);
                    let record = self.end_session(
                        state,
                        store,
                        SessionOutcome::Interrupted,
                        format!("黑名单应用「{name}」进入了前台。"),
                        now,
                    );
                    return vec![EngineEvent::Ended(record)];
                }
            }
        }

        let idle_limit_minutes = state.settings.idle_interrupt_minutes;
        if idle_limit_minutes > 0 {
            eprintln!("[dbg] tick idle begin");
            let idle_ms = platform.idle_milliseconds();
            eprintln!("[dbg] tick idle done idle_ms={idle_ms}");
            if idle_ms >= idle_limit_minutes as u64 * 60_000 {
                let record = self.end_session(
                    state,
                    store,
                    SessionOutcome::Interrupted,
                    format!("电脑已连续 {idle_limit_minutes} 分钟没有操作，本次专注被中断。"),
                    now,
                );
                return vec![EngineEvent::Ended(record)];
            }
        }

        if (now - self.last_saved_heartbeat_utc).num_seconds() >= 15 {
            if let Some(session) = state.active_session.as_mut() {
                session.last_heartbeat_utc = now;
            }
            self.last_saved_heartbeat_utc = now;
            store.try_save(state);
        }

        self.tick_event(state, now).into_iter().collect()
    }

    fn end_session(
        &mut self,
        state: &mut AppState,
        store: &StateStore,
        outcome: SessionOutcome,
        reason: String,
        now: DateTime<Utc>,
    ) -> FocusRecord {
        let session = state
            .active_session
            .take()
            .expect("end_session requires an active session");
        let mut elapsed = (now - session.started_utc).num_seconds().max(0);
        if outcome == SessionOutcome::Completed {
            elapsed = elapsed.max(session.target_minutes.max(1) as i64 * 60);
        }
        let record = FocusRecord {
            id: session.id,
            tree_id: session.tree_id,
            goal_title: session.goal_title,
            target_minutes: session.target_minutes,
            elapsed_seconds: elapsed,
            started_utc: session.started_utc,
            ended_utc: now,
            outcome,
            reason,
        };
        state.records.insert(0, record.clone());
        store.try_save(state);
        record
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TreeSpecies;
    use std::cell::RefCell;
    use std::path::PathBuf;

    struct MockPlatform {
        foreground: Option<String>,
        idle_ms: u64,
        power_resume: bool,
    }

    impl FocusPlatform for MockPlatform {
        fn foreground_process(&mut self) -> Option<String> {
            self.foreground.clone()
        }
        fn idle_milliseconds(&self) -> u64 {
            self.idle_ms
        }
        fn take_power_resume(&mut self) -> bool {
            let pending = self.power_resume;
            self.power_resume = false;
            pending
        }
    }

    fn setup(name: &str) -> (AppState, StateStore, FocusEngine, MockPlatform) {
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "kyoto-engine-test-{name}-{}",
            Uuid::new_v4()
        ));
        let store = StateStore::at(dir, None);
        let state = AppState::default();
        let engine = FocusEngine::new();
        let platform = MockPlatform {
            foreground: None,
            idle_ms: 0,
            power_resume: false,
        };
        (state, store, engine, platform)
    }

    fn tick_at(
        engine: &mut FocusEngine,
        state: &mut AppState,
        store: &StateStore,
        platform: &mut MockPlatform,
        t: DateTime<Utc>,
    ) -> Vec<EngineEvent> {
        engine.tick(state, store, platform, t)
    }

    #[test]
    fn start_sets_default_title_and_persists() {
        let (mut state, store, mut engine, _platform) = setup("start");
        let now = Utc::now();
        let events = engine
            .start(&mut state, &store, "ume", "   ", 25, now)
            .expect("start");
        assert!(!events.is_empty());
        let session = state.active_session.as_ref().unwrap();
        assert_eq!(session.goal_title, "一段安静的时间");
        assert_eq!(session.target_minutes, 25);
        assert_eq!(state.settings.selected_tree_id, "ume");
        assert_eq!(state.settings.goal_title, "");
        let reloaded = store.load();
        assert!(reloaded.active_session.is_some());
    }

    #[test]
    fn start_twice_is_rejected() {
        let (mut state, store, mut engine, _platform) = setup("twice");
        let now = Utc::now();
        assert!(engine
            .start(&mut state, &store, "ume", "a", 25, now)
            .is_some());
        assert!(engine
            .start(&mut state, &store, "ume", "a", 25, now)
            .is_none());
    }

    #[test]
    fn tick_is_throttled_and_reports_progress() {
        let (mut state, store, mut engine, mut platform) = setup("tick");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        // Same instant: throttled.
        assert!(tick_at(
            &mut engine,
            &mut state,
            &store,
            &mut platform,
            t0 + Duration::milliseconds(300)
        )
        .is_empty());
        let events = tick_at(
            &mut engine,
            &mut state,
            &store,
            &mut platform,
            t0 + Duration::seconds(10),
        );
        assert_eq!(events.len(), 1);
        match &events[0] {
            EngineEvent::Tick {
                elapsed_seconds,
                remaining_seconds,
                progress,
            } => {
                assert_eq!(*elapsed_seconds, 10);
                assert_eq!(*remaining_seconds, 1490);
                assert!((*progress - 10.0 / 1500.0).abs() < 1e-9);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn completes_at_target_and_records() {
        let (mut state, store, mut engine, mut platform) = setup("complete");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 1, t0)
            .unwrap();
        let mut t = t0;
        let mut ended = None;
        for _ in 0..7 {
            t += Duration::seconds(10);
            let events = tick_at(&mut engine, &mut state, &store, &mut platform, t);
            if let Some(EngineEvent::Ended(record)) = events.into_iter().next() {
                ended = Some(record);
                break;
            }
        }
        let record = ended.expect("should complete");
        assert_eq!(record.outcome, SessionOutcome::Completed);
        assert!(record.elapsed_seconds >= 60);
        assert!(state.active_session.is_none());
        assert_eq!(state.records.len(), 1);
        assert_eq!(state.completed_count(), 1);
        assert_eq!(store.load().records.len(), 1);
    }

    #[test]
    fn power_resume_event_interrupts_active_session() {
        let (mut state, store, mut engine, mut platform) = setup("power-resume");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        platform.power_resume = true;
        let events = tick_at(&mut engine, &mut state, &store, &mut platform, t0 + Duration::seconds(2));
        let EngineEvent::Ended(record) = &events[0] else {
            panic!("expected suspend interruption, got {events:?}");
        };
        assert_eq!(record.outcome, SessionOutcome::Interrupted);
        assert!(record.reason.contains("休眠"));
        assert!(state.active_session.is_none());
    }

    #[test]
    fn power_resume_event_is_drained_while_idle() {
        let (mut state, store, mut engine, mut platform) = setup("power-resume-idle");
        platform.power_resume = true;
        let t0 = Utc::now();
        let events = tick_at(&mut engine, &mut state, &store, &mut platform, t0 + Duration::seconds(1));
        assert!(events.is_empty());
        assert!(!platform.power_resume);
        // A session started afterwards is not interrupted by the stale event.
        engine
            .start(&mut state, &store, "ume", "read", 25, t0 + Duration::seconds(2))
            .unwrap();
        let events = tick_at(&mut engine, &mut state, &store, &mut platform, t0 + Duration::seconds(4));
        assert!(matches!(events[0], EngineEvent::Tick { .. }));
    }

    #[test]
    fn backward_wall_clock_does_not_stall_processing() {
        let (mut state, store, mut engine, mut platform) = setup("clock-rollback");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        // The system clock is moved ten seconds backwards.
        let events = tick_at(&mut engine, &mut state, &store, &mut platform, t0 - Duration::seconds(10));
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], EngineEvent::Tick { .. }));
        // A later, still-earlier-than-start tick is also processed rather than
        // being swallowed forever by the throttle.
        let events = tick_at(&mut engine, &mut state, &store, &mut platform, t0 - Duration::seconds(9));
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], EngineEvent::Tick { .. }));
    }

    #[test]
    fn long_gap_interrupts_as_sleep() {
        let (mut state, store, mut engine, mut platform) = setup("gap");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        let events = tick_at(
            &mut engine,
            &mut state,
            &store,
            &mut platform,
            t0 + Duration::seconds(25),
        );
        let EngineEvent::Ended(record) = &events[0] else {
            panic!("expected end");
        };
        assert_eq!(record.outcome, SessionOutcome::Interrupted);
        assert!(record.reason.contains("休眠"));
    }

    #[test]
    fn blacklist_match_is_case_insensitive_and_normalized() {
        let (mut state, store, mut engine, mut platform) = setup("blacklist");
        state.settings.blacklist = vec!["Steam.exe".into(), "chrome".into()];
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        platform.foreground = Some("STEAM.EXE".into());
        let events = tick_at(
            &mut engine,
            &mut state,
            &store,
            &mut platform,
            t0 + Duration::seconds(2),
        );
        let EngineEvent::Ended(record) = &events[0] else {
            panic!("expected end");
        };
        assert_eq!(record.outcome, SessionOutcome::Interrupted);
        assert!(record.reason.contains("黑名单应用"));
        assert!(record.reason.contains("STEAM.EXE"));
    }

    #[test]
    fn blacklist_disabled_does_not_interrupt() {
        let (mut state, store, mut engine, mut platform) = setup("blacklist-off");
        state.settings.blacklist = vec!["steam.exe".into()];
        state.settings.blacklist_enabled = false;
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        platform.foreground = Some("steam.exe".into());
        let events = tick_at(
            &mut engine,
            &mut state,
            &store,
            &mut platform,
            t0 + Duration::seconds(2),
        );
        assert!(matches!(events[0], EngineEvent::Tick { .. }));
    }

    #[test]
    fn idle_threshold_interrupts_unless_zero() {
        let (mut state, store, mut engine, mut platform) = setup("idle");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        platform.idle_ms = 15 * 60 * 1000;
        let events = tick_at(
            &mut engine,
            &mut state,
            &store,
            &mut platform,
            t0 + Duration::seconds(2),
        );
        let EngineEvent::Ended(record) = &events[0] else {
            panic!("expected end");
        };
        assert_eq!(record.outcome, SessionOutcome::Interrupted);
        assert!(record.reason.contains("15 分钟没有操作"));

        // With the rule disabled, the same idle time is fine.
        let (mut state, store, mut engine, mut platform) = setup("idle-off");
        state.settings.idle_interrupt_minutes = 0;
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        platform.idle_ms = 999 * 60 * 1000;
        let events = tick_at(
            &mut engine,
            &mut state,
            &store,
            &mut platform,
            t0 + Duration::seconds(2),
        );
        assert!(matches!(events[0], EngineEvent::Tick { .. }));
    }

    #[test]
    fn heartbeat_is_saved_every_15_seconds() {
        let (mut state, store, mut engine, mut platform) = setup("heartbeat");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        tick_at(&mut engine, &mut state, &store, &mut platform, t0 + Duration::seconds(10));
        assert_eq!(
            state.active_session.as_ref().unwrap().last_heartbeat_utc,
            t0
        );
        tick_at(&mut engine, &mut state, &store, &mut platform, t0 + Duration::seconds(16));
        assert_eq!(
            state.active_session.as_ref().unwrap().last_heartbeat_utc,
            t0 + Duration::seconds(16)
        );
        assert_eq!(
            store.load().active_session.unwrap().last_heartbeat_utc,
            t0 + Duration::seconds(16)
        );
    }

    #[test]
    fn stale_heartbeat_interrupts_on_resume() {
        let (mut state, store, mut engine, _platform) = setup("resume-stale");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        let events = engine.resume_if_possible(&mut state, &store, t0 + Duration::seconds(91));
        let EngineEvent::Ended(record) = &events[0] else {
            panic!("expected end");
        };
        assert_eq!(record.outcome, SessionOutcome::Interrupted);
        assert!(record.reason.contains("90 秒"));
        assert!(state.active_session.is_none());
        assert_eq!(state.records.len(), 1);
    }

    #[test]
    fn fresh_heartbeat_resumes_with_tick() {
        let (mut state, store, mut engine, _platform) = setup("resume-fresh");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        let events = engine.resume_if_possible(&mut state, &store, t0 + Duration::seconds(30));
        assert!(matches!(events[0], EngineEvent::Tick { .. }));
        assert!(state.active_session.is_some());
    }

    #[test]
    fn abandon_records_reason_and_does_not_count_as_completed() {
        let (mut state, store, mut engine, _platform) = setup("abandon");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        let record = engine
            .abandon(&mut state, &store, t0 + Duration::seconds(5))
            .unwrap();
        assert_eq!(record.outcome, SessionOutcome::Abandoned);
        assert_eq!(record.reason, "主动结束了本次专注。");
        assert_eq!(state.completed_count(), 0);
        assert!(state.active_session.is_none());
        assert!(engine
            .abandon(&mut state, &store, t0 + Duration::seconds(6))
            .is_none());
    }

    #[test]
    fn interrupt_for_exit_has_its_own_reason() {
        let (mut state, store, mut engine, _platform) = setup("exit");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "read", 25, t0)
            .unwrap();
        let record = engine
            .interrupt_for_exit(&mut state, &store, t0 + Duration::seconds(5))
            .unwrap();
        assert_eq!(record.outcome, SessionOutcome::Interrupted);
        assert_eq!(record.reason, "专注尚未完成时退出了程序。");
    }

    #[test]
    fn target_is_clamped_between_1_and_480_minutes() {
        let (mut state, store, mut engine, _platform) = setup("clamp");
        let t0 = Utc::now();
        engine
            .start(&mut state, &store, "ume", "a", 9999, t0)
            .unwrap();
        assert_eq!(state.active_session.as_ref().unwrap().target_minutes, 480);
        assert_eq!(state.settings.selected_minutes, 480);
        let rec = engine
            .abandon(&mut state, &store, t0 + Duration::seconds(1))
            .unwrap();
        assert_eq!(rec.target_minutes, 480);
        engine
            .start(&mut state, &store, "ume", "a", -5, t0)
            .unwrap();
        assert_eq!(state.active_session.as_ref().unwrap().target_minutes, 1);
        assert_eq!(state.settings.selected_minutes, 5);
    }

    // Keep a tree helper around so unused-import warnings never mask breakage
    // if the model changes.
    #[test]
    fn model_helper_compiles() {
        let tree = TreeSpecies {
            id: "x".into(),
            name_jp: "x".into(),
            kana: String::new(),
            name_zh: String::new(),
            scientific: String::new(),
            tier: 0,
            season: String::new(),
            habitat: String::new(),
            accent: "#000000".into(),
            description: String::new(),
            visual: String::new(),
        };
        let _ = (tree.minimum_minutes(), RefCell::new(1));
    }
}
