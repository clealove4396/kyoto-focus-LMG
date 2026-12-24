//! The eframe application: window chrome, pages, modals, tray and the
//! desktop tree viewport.

use std::time::{Duration, Instant};

use chrono::{Local, Utc};
use eframe::egui::{
    self, Align, Align2, Color32, Context, CursorIcon, Frame, Id, Key, Layout, Margin, Pos2, Rect,
    Response, RichText, Rounding, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2,
    ViewportBuilder, ViewportClass, ViewportCommand, ViewportId, WindowLevel,
};
use eframe::egui::{pos2, vec2};
use eframe::{App, CreationContext};

use crate::assets::TextureCache;
use crate::catalog;
use crate::engine::{EngineEvent, FocusEngine, FocusPlatform};
use crate::model::{self, AppState, FocusRecord, SessionOutcome, TreeSpecies};
use crate::platform::{self, RunningApp, WindowsPlatform};
use crate::store::StateStore;
use crate::tray::{Tray, TrayAction};
use crate::ui::{self, BtnKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Guide,
    Forest,
    Settings,
}

struct TreePickerState {
    query: String,
    selected: usize,
    scroll_to_selected: bool,
}

struct ProcessPickerState {
    apps: Vec<RunningApp>,
    query: String,
    selected: Option<String>,
}

enum Modal {
    TreePicker(TreePickerState),
    TreeDetail { tree_idx: usize },
    ProcessPicker(ProcessPickerState),
    Outcome(FocusRecord),
    ConfirmAbandon,
    ConfirmExit,
}

#[derive(Clone, Copy)]
enum ConfirmKind {
    Abandon,
    Exit,
}

pub struct KyotoApp {
    store: StateStore,
    state: AppState,
    trees: Vec<TreeSpecies>,
    engine: FocusEngine,
    textures: TextureCache,
    platform: WindowsPlatform,
    tray: Option<Tray>,
    page: Page,

    // Live timing values for the active session, driven by engine events.
    elapsed_seconds: i64,
    remaining_seconds: i64,
    progress: f64,
    last_interruption: String,

    goal_input: String,
    blacklist_input: String,
    blacklist_error: String,
    guide_tier: Option<i32>,
    modal: Option<Modal>,

    main_hidden: bool,
    exit_requested: bool,
    tray_hint_shown: bool,
    desktop_open_applied: bool,
    desktop_applied_topmost: Option<bool>,
    tray_checked_desktop: Option<bool>,
    last_tooltip: String,
    start_instant: Instant,
}

fn configure_fonts_and_style(ctx: &Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "noto-sans".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/NotoSansCJKsc-Regular.otf"))
            .into(),
    );
    fonts.font_data.insert(
        "noto-serif".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/NotoSerifCJKsc-Regular.otf"))
            .into(),
    );
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "noto-sans".to_owned());
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .push("noto-sans".to_owned());
    fonts
        .families
        .entry(ui::serif_family())
        .or_default()
        .insert(0, "noto-serif".to_owned());
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.override_text_color = Some(ui::INK);
    style.visuals.panel_fill = ui::PAPER;
    style.visuals.window_fill = ui::PAPER;
    style.visuals.window_stroke = Stroke::new(1.0_f32, ui::LINE);
    style.visuals.window_rounding = Rounding::same(6.0);
    style.visuals.selection.bg_fill = ui::MOSS;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ui::CREAM);
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(8.0, 4.0);
    style.spacing.scroll = egui::style::ScrollStyle::thin();
    ctx.set_style(style);
}

impl KyotoApp {
    pub fn new(cc: &CreationContext<'_>) -> Self {
        configure_fonts_and_style(&cc.egui_ctx);
        let mut app = Self::with_store(StateStore::new());
        if let Some((rgba, width, height)) = crate::assets::app_icon_rgba() {
            app.tray = Tray::new(rgba, width, height);
        }
        #[cfg(debug_assertions)]
        if app.tray.is_none() {
            eprintln!("[kyoto] warning: system tray icon could not be created");
        }
        if app.state.active_session.is_some() {
            let now = Utc::now();
            let events = app.engine.resume_if_possible(&mut app.state, &app.store, now);
            app.handle_events(&cc.egui_ctx, events);
        }
        #[cfg(debug_assertions)]
        app.apply_debug_preview_env();
        app.sync_tray();
        app
    }

    /// Construct the app around a given state store without touching the tray
    /// or any windowing state. `new` and the UI integration tests both use it.
    fn with_store(store: StateStore) -> Self {
        let state = store.load();
        let trees = catalog::load_trees();
        let engine = FocusEngine::new();
        let goal_input = state.settings.goal_title.clone();
        let remaining_seconds = state.settings.selected_minutes as i64 * 60;
        Self {
            store,
            state,
            trees,
            engine,
            textures: TextureCache::new(),
            platform: WindowsPlatform,
            tray: None,
            page: Page::Home,
            elapsed_seconds: 0,
            remaining_seconds,
            progress: 0.0,
            last_interruption: String::new(),
            goal_input,
            blacklist_input: String::new(),
            blacklist_error: String::new(),
            guide_tier: None,
            modal: None,
            main_hidden: false,
            exit_requested: false,
            tray_hint_shown: false,
            desktop_open_applied: false,
            desktop_applied_topmost: None,
            tray_checked_desktop: None,
            last_tooltip: String::new(),
            start_instant: Instant::now(),
        }
    }

    /// Debug-build-only hooks used to open a specific page or modal for
    /// screenshot-based UI review. Release builds never read these variables.
    #[cfg(debug_assertions)]
    fn apply_debug_preview_env(&mut self) {
        if let Ok(page) = std::env::var("KYOTO_TEST_PAGE") {
            self.page = match page.as_str() {
                "guide" => Page::Guide,
                "forest" => Page::Forest,
                "settings" => Page::Settings,
                _ => Page::Home,
            };
        }
        if let Ok(modal) = std::env::var("KYOTO_TEST_MODAL") {
            match modal.as_str() {
                "tree-picker" => {
                    let selected = self.tree_index_by_id(&self.state.settings.selected_tree_id);
                    self.modal = Some(Modal::TreePicker(TreePickerState {
                        query: String::new(),
                        selected,
                        scroll_to_selected: false,
                    }));
                }
                "tree-detail" => {
                    self.modal = Some(Modal::TreeDetail { tree_idx: 2 });
                }
                "process-picker" => {
                    let apps = platform::windowed_apps();
                    let selected = apps.first().map(|a| a.process_name.clone());
                    self.modal = Some(Modal::ProcessPicker(ProcessPickerState {
                        apps,
                        query: String::new(),
                        selected,
                    }));
                }
                "confirm-abandon" => self.modal = Some(Modal::ConfirmAbandon),
                "confirm-exit" => self.modal = Some(Modal::ConfirmExit),
                kind @ ("outcome-completed" | "outcome-interrupted" | "outcome-abandoned") => {
                    let now = Utc::now();
                    let (outcome, reason) = match kind {
                        "outcome-completed" => (SessionOutcome::Completed, String::new()),
                        "outcome-interrupted" => (
                            SessionOutcome::Interrupted,
                            "黑名单应用「steam.exe」进入了前台。".to_string(),
                        ),
                        _ => (
                            SessionOutcome::Abandoned,
                            "主动结束了本次专注。".to_string(),
                        ),
                    };
                    let record = FocusRecord {
                        id: uuid::Uuid::new_v4(),
                        tree_id: "somei_yoshino".to_string(),
                        goal_title: "读完这一章".to_string(),
                        target_minutes: 25,
                        elapsed_seconds: if outcome == SessionOutcome::Completed { 1500 } else { 640 },
                        started_utc: now - chrono::Duration::seconds(640),
                        ended_utc: now,
                        outcome,
                        reason,
                    };
                    self.elapsed_seconds = record.elapsed_seconds;
                    self.remaining_seconds = 0;
                    self.progress = if outcome == SessionOutcome::Completed {
                        1.0
                    } else {
                        640.0 / 1500.0
                    };
                    self.modal = Some(Modal::Outcome(record));
                }
                _ => {}
            }
        }
        if let Ok(active) = std::env::var("KYOTO_TEST_ACTIVE") {
            if !active.is_empty() && self.state.active_session.is_none() {
                let now = Utc::now();
                let tree_id = self.state.settings.selected_tree_id.clone();
                let minutes = self.state.settings.selected_minutes.max(25);
                if self
                    .engine
                    .start(&mut self.state, &self.store, &tree_id, "读完这一章", minutes, now)
                    .is_some()
                {
                    let total = minutes as i64 * 60;
                    let elapsed = match active.as_str() {
                        "medium" => total * 6 / 10,
                        "mature" => total * 84 / 100,
                        _ => total - 600,
                    };
                    self.elapsed_seconds = elapsed;
                    self.remaining_seconds = (total - elapsed).max(0);
                    self.progress = elapsed as f64 / total as f64;
                    if let Some(session) = self.state.active_session.as_mut() {
                        session.started_utc = now - chrono::Duration::seconds(elapsed);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // State helpers
    // ------------------------------------------------------------------

    fn is_active(&self) -> bool {
        self.state.active_session.is_some()
    }

    fn tree_by_id(&self, id: &str) -> Option<&TreeSpecies> {
        self.trees.iter().find(|t| t.id.eq_ignore_ascii_case(id))
    }

    fn tree_index_by_id(&self, id: &str) -> usize {
        self.trees
            .iter()
            .position(|t| t.id.eq_ignore_ascii_case(id))
            .unwrap_or(0)
    }

    fn selected_tree(&self) -> &TreeSpecies {
        self.tree_by_id(&self.state.settings.selected_tree_id)
            .unwrap_or(&self.trees[0])
    }

    fn active_tree(&self) -> Option<&TreeSpecies> {
        self.state
            .active_session
            .as_ref()
            .and_then(|s| self.tree_by_id(&s.tree_id))
    }

    fn display_tree(&self) -> &TreeSpecies {
        self.active_tree().unwrap_or_else(|| self.selected_tree())
    }

    fn can_start(&self) -> bool {
        !self.is_active()
            && self.state.settings.selected_minutes >= self.selected_tree().minimum_minutes()
    }

    fn view_progress(&self) -> f64 {
        // Keep showing the final growth after a session ends (100% on
        // completion, the interrupted ratio on interruption) until the user
        // changes the duration or tree, which resets the idle preview.
        self.progress
    }

    fn remaining_text(&self) -> String {
        if self.is_active() {
            model::format_seconds(self.remaining_seconds)
        } else {
            model::format_seconds(self.state.settings.selected_minutes as i64 * 60)
        }
    }

    fn target_minutes(&self) -> i32 {
        self.state
            .active_session
            .as_ref()
            .map(|s| s.target_minutes)
            .unwrap_or(self.state.settings.selected_minutes)
    }

    fn active_goal_title(&self) -> String {
        self.state
            .active_session
            .as_ref()
            .map(|s| {
                if s.goal_title.trim().is_empty() {
                    "一段安静的时间".to_string()
                } else {
                    s.goal_title.clone()
                }
            })
            .unwrap_or_else(|| "一段安静的时间".to_string())
    }

    fn validation_text(&self) -> String {
        let tree = self.selected_tree();
        let minutes = self.state.settings.selected_minutes;
        if minutes >= tree.minimum_minutes() {
            format!(
                "{}，目标达到 {} 分钟即可培育。",
                tree.tier_japanese(),
                tree.minimum_minutes()
            )
        } else {
            format!(
                "{}属于{}，目标至少需要 {} 分钟。",
                tree.name_jp,
                tree.tier_label(),
                tree.minimum_minutes()
            )
        }
    }

    fn idle_rule_text(&self) -> String {
        let minutes = self.state.settings.idle_interrupt_minutes;
        if minutes == 0 {
            "仅系统休眠会中断".to_string()
        } else {
            format!("无操作 {minutes} 分钟或系统休眠会中断")
        }
    }

    fn blacklist_summary(&self) -> String {
        if !self.state.settings.blacklist_enabled {
            "黑名单检查已关闭".to_string()
        } else if self.state.settings.blacklist.is_empty() {
            "尚未添加需要避开的程序".to_string()
        } else {
            format!(
                "专注时会检查 {} 个前台应用",
                self.state.settings.blacklist.len()
            )
        }
    }

    fn collection_progress_text(&self) -> String {
        format!(
            "{} / {}",
            self.state.collected_tree_count(),
            self.trees.len()
        )
    }

    fn set_selected_minutes(&mut self, minutes: i32) {
        let clamped = minutes.clamp(5, 480);
        if self.state.settings.selected_minutes != clamped {
            self.state.settings.selected_minutes = clamped;
            self.store.try_save(&mut self.state);
            if !self.is_active() {
                self.progress = 0.0;
                self.elapsed_seconds = 0;
                self.remaining_seconds = clamped as i64 * 60;
            }
        }
    }

    fn set_selected_tree(&mut self, idx: usize) {
        if self.is_active() || idx >= self.trees.len() {
            return;
        }
        let (id, minimum) = {
            let t = &self.trees[idx];
            (t.id.clone(), t.minimum_minutes())
        };
        self.state.settings.selected_tree_id = id;
        if self.state.settings.selected_minutes < minimum {
            self.state.settings.selected_minutes = minimum;
        }
        self.store.try_save(&mut self.state);
        self.progress = 0.0;
        self.elapsed_seconds = 0;
        self.remaining_seconds = self.state.settings.selected_minutes as i64 * 60;
    }

    fn set_desktop_visible(&mut self, visible: bool) {
        if self.state.settings.show_desktop_tree != visible {
            self.state.settings.show_desktop_tree = visible;
            self.store.try_save(&mut self.state);
        }
    }

    fn toggle_desktop_visible(&mut self) {
        let visible = !self.state.settings.show_desktop_tree;
        self.set_desktop_visible(visible);
    }

    fn set_desktop_topmost(&mut self, topmost: bool) {
        if self.state.settings.desktop_tree_topmost != topmost {
            self.state.settings.desktop_tree_topmost = topmost;
            self.store.try_save(&mut self.state);
        }
    }

    fn set_idle_minutes(&mut self, minutes: i32) {
        let clamped = minutes.clamp(0, 240);
        if self.state.settings.idle_interrupt_minutes != clamped {
            self.state.settings.idle_interrupt_minutes = clamped;
            self.store.try_save(&mut self.state);
        }
    }

    fn add_blacklist(&mut self, value: &str) -> Result<(), String> {
        let normalized = platform::normalize_process_name(value);
        if normalized.is_empty() {
            return Err("请输入应用名称，例如 steam.exe".to_string());
        }
        if platform::process_name_eq(&normalized, &platform::current_process_name()) {
            return Err("不用把京都专注轻机枪自己加进来。".to_string());
        }
        if self
            .state
            .settings
            .blacklist
            .iter()
            .any(|item| platform::process_name_eq(item, &normalized))
        {
            return Err("这个应用已经在黑名单里了。".to_string());
        }
        self.state.settings.blacklist.push(normalized);
        self.store.try_save(&mut self.state);
        Ok(())
    }

    fn remove_blacklist(&mut self, value: &str) {
        if let Some(pos) = self
            .state
            .settings
            .blacklist
            .iter()
            .position(|item| item.eq_ignore_ascii_case(value))
        {
            self.state.settings.blacklist.remove(pos);
            self.store.try_save(&mut self.state);
        }
    }

    // ------------------------------------------------------------------
    // Session lifecycle and notifications
    // ------------------------------------------------------------------

    fn start_session(&mut self, ctx: &Context) {
        if !self.can_start() {
            return;
        }
        let tree_id = self.selected_tree().id.clone();
        let goal = self.goal_input.clone();
        let minutes = self.state.settings.selected_minutes;
        let now = Utc::now();
        // Drop any stale resume broadcast from before this session started.
        let _ = self.platform.take_power_resume();
        if let Some(events) =
            self.engine
                .start(&mut self.state, &self.store, &tree_id, &goal, minutes, now)
        {
            self.last_interruption.clear();
            self.goal_input = self.state.settings.goal_title.clone();
            self.handle_events(ctx, events);
        }
    }

    fn handle_events(&mut self, ctx: &Context, events: Vec<EngineEvent>) {
        for event in events {
            match event {
                EngineEvent::Tick {
                    elapsed_seconds,
                    remaining_seconds,
                    progress,
                } => {
                    self.elapsed_seconds = elapsed_seconds;
                    self.remaining_seconds = remaining_seconds;
                    self.progress = progress;
                }
                EngineEvent::Ended(record) => {
                    self.last_interruption = if record.outcome == SessionOutcome::Interrupted {
                        record.reason.clone()
                    } else {
                        String::new()
                    };
                    self.elapsed_seconds = record.elapsed_seconds;
                    self.remaining_seconds = 0;
                    if record.outcome == SessionOutcome::Completed {
                        self.progress = 1.0;
                    } else {
                        let target = record.target_minutes.max(1) as f64 * 60.0;
                        self.progress = (record.elapsed_seconds as f64 / target).clamp(0.0, 1.0);
                    }
                    let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
                    if self.main_hidden || minimized {
                        let tree_name = self
                            .tree_by_id(&record.tree_id)
                            .map(|t| t.name_jp.clone())
                            .unwrap_or_else(|| "一株树".to_string());
                        let (title, message) = if record.outcome == SessionOutcome::Completed {
                            ("樹成", format!("{tree_name} 已收入森里。"))
                        } else {
                            ("专注中断", record.reason.clone())
                        };
                        self.balloon(title, &message);
                    } else {
                        self.modal = Some(Modal::Outcome(record));
                        // The original owned dialog activated itself; bring
                        // the main window forward so the result is visible
                        // even if another app was covering it.
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                    }
                }
            }
        }
    }

    fn balloon(&self, title: &str, message: &str) {
        let _ = winrt_notification::Toast::new(winrt_notification::Toast::POWERSHELL_APP_ID)
            .title(title)
            .text1(message)
            .show();
    }

    fn hide_to_tray(&mut self, ctx: &Context) {
        if self.tray.is_none() {
            // No tray icon to return from: treat this like the original exit
            // path and record an active session as interrupted before leaving.
            if self.is_active() {
                let now = Utc::now();
                let _ = self
                    .engine
                    .interrupt_for_exit(&mut self.state, &self.store, now);
                self.last_interruption = "专注尚未完成时退出了程序。".to_string();
            }
            self.exit_now(ctx);
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        self.main_hidden = true;
        if !self.tray_hint_shown {
            self.tray_hint_shown = true;
            if self.is_active() {
                self.balloon("京都专注轻机枪仍在运行", "窗口已收进托盘，专注计时会继续。");
            } else {
                self.balloon("京都专注轻机枪仍在运行", "从托盘图标可以随时打开。");
            }
        }
    }

    fn show_main(&mut self, ctx: &Context) {
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        self.main_hidden = false;
    }

    fn request_exit(&mut self, ctx: &Context) {
        if self.is_active() {
            self.show_main(ctx);
            self.modal = Some(Modal::ConfirmExit);
        } else {
            self.exit_now(ctx);
        }
    }

    fn exit_now(&mut self, ctx: &Context) {
        self.exit_requested = true;
        if let Some(tray) = &self.tray {
            tray.hide();
        }
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn poll_tray(&mut self, ctx: &Context) {
        let actions = self
            .tray
            .as_ref()
            .map(|tray| tray.poll())
            .unwrap_or_default();
        for action in actions {
            match action {
                TrayAction::OpenMain => self.show_main(ctx),
                TrayAction::ToggleDesktop => {
                    let visible = !self.state.settings.show_desktop_tree;
                    self.set_desktop_visible(visible);
                }
                TrayAction::Exit => self.request_exit(ctx),
            }
        }
    }

    fn sync_tray(&mut self) {
        let Some(tray) = &self.tray else { return };
        let tooltip = if self.is_active() {
            format!("京都专注轻机枪 · {}", self.remaining_text())
        } else {
            "京都专注轻机枪 · 静候一树".to_string()
        };
        if tooltip != self.last_tooltip {
            tray.set_tooltip(&tooltip);
            self.last_tooltip = tooltip;
        }
        let visible = self.state.settings.show_desktop_tree;
        if self.tray_checked_desktop != Some(visible) {
            tray.set_desktop_checked(visible);
            self.tray_checked_desktop = Some(visible);
        }
    }

    // ------------------------------------------------------------------
    // Window chrome
    // ------------------------------------------------------------------

    fn titlebar_ui(&mut self, ctx: &Context) {
        egui::TopBottomPanel::top("kyoto-titlebar")
            .exact_height(44.0)
            .frame(Frame::none().fill(ui::INK_DEEP))
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                let btn_w = 38.0;
                let btn_h = 30.0;
                let close_rect = Rect::from_center_size(
                    pos2(bar.right() - 8.0 - btn_w / 2.0, bar.center().y),
                    vec2(btn_w, btn_h),
                );
                let max_rect = close_rect.translate(vec2(-btn_w, 0.0));
                let min_rect = max_rect.translate(vec2(-btn_w, 0.0));
                let drag_rect =
                    Rect::from_min_max(bar.min, pos2(min_rect.left(), bar.bottom()));

                let drag_resp = ui.interact(drag_rect, ui.id().with("title-drag"), Sense::click_and_drag());
                if drag_resp.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if drag_resp.double_clicked() {
                    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                }

                let min_resp = ui.interact(min_rect, ui.id().with("win-min"), Sense::click());
                let max_resp = ui.interact(max_rect, ui.id().with("win-max"), Sense::click());
                let close_resp = ui.interact(close_rect, ui.id().with("win-close"), Sense::click());
                if min_resp.clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                if max_resp.clicked() {
                    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                }
                if close_resp.clicked() {
                    self.hide_to_tray(ctx);
                }

                let p = ui.painter();
                p.circle_filled(
                    pos2(bar.left() + 18.0 + 9.0, bar.center().y),
                    9.0,
                    ui::VERMILION,
                );
                p.text(
                    pos2(bar.left() + 27.0, bar.center().y),
                    Align2::CENTER_CENTER,
                    "京",
                    ui::serif(9.0),
                    Color32::from_rgb(0xFF, 0xF8, 0xEA),
                );
                let brand = p.text(
                    pos2(bar.left() + 36.0, bar.center().y),
                    Align2::LEFT_CENTER,
                    "K Y O T O   F O C U S",
                    ui::sans(9.0),
                    ui::DARK_HIGHLIGHT,
                );
                p.text(
                    pos2(brand.right() + 2.0, bar.center().y),
                    Align2::LEFT_CENTER,
                    " /  L I G H T  M A C H I N E  G U N",
                    ui::sans(8.0),
                    ui::DARK_SECONDARY,
                );

                for (rect, glyph, resp, is_close) in [
                    (min_rect, "−", &min_resp, false),
                    (max_rect, "□", &max_resp, false),
                    (close_rect, "×", &close_resp, true),
                ] {
                    let hovered = resp.hovered();
                    if hovered {
                        let bg = if is_close {
                            ui::VERMILION
                        } else {
                            Color32::from_rgb(0x35, 0x40, 0x35)
                        };
                        p.rect_filled(rect, Rounding::same(2.0), bg);
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    p.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        glyph,
                        ui::sans(12.0),
                        if hovered {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(0xC7, 0xCA, 0xBB)
                        },
                    );
                }
            });
    }

    fn sidebar_ui(&mut self, ctx: &Context) {
        egui::SidePanel::left("kyoto-sidebar")
            .exact_width(236.0)
            .resizable(false)
            .frame(Frame::none().fill(ui::INK))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let crest = self.textures.get(ctx, "generated/ui/crest.png");
                let crest_rect = Rect::from_min_size(
                    pos2(rect.left() + 26.0, rect.top() + 26.0),
                    vec2(48.0, 48.0),
                );
                ui::draw_image_contain(ui.painter(), crest, crest_rect, Color32::WHITE);

                let title_rect = ui.painter().text(
                    pos2(rect.left() + 26.0, rect.top() + 86.0),
                    Align2::LEFT_TOP,
                    "京都",
                    ui::serif(30.0),
                    Color32::from_rgb(0xF5, 0xEE, 0xDD),
                );
                ui.painter().text(
                    pos2(title_rect.right() + 9.0, title_rect.bottom() - 6.0),
                    Align2::LEFT_BOTTOM,
                    "FOCUS · LMG",
                    ui::sans(7.0),
                    ui::DARK_GOLD,
                );
                ui.painter().text(
                    pos2(rect.left() + 27.0, rect.top() + 124.0),
                    Align2::LEFT_TOP,
                    "专注轻机枪",
                    ui::sans(12.0),
                    Color32::from_rgb(0xE2, 0xD7, 0xC5),
                );
                ui.painter().text(
                    pos2(rect.left() + 27.0, rect.top() + 146.0),
                    Align2::LEFT_TOP,
                    "KYOTO FOCUS · LIGHT MACHINE GUN",
                    ui::sans(7.0),
                    ui::DARK_SECONDARY,
                );
                ui.painter().text(
                    pos2(rect.left() + 27.0, rect.top() + 161.0),
                    Align2::LEFT_TOP,
                    "三十二株京都之木",
                    ui::sans(9.0),
                    ui::DARK_SECONDARY,
                );

                let nav_start = rect.top() + 196.0;
                let items = [
                    ("一 樹", "F O C U S", Page::Home),
                    ("図 鑑", "F I E L D   G U I D E", Page::Guide),
                    ("森 歴", "J O U R N A L", Page::Forest),
                    ("設 定", "R U L E S", Page::Settings),
                ];
                for (i, (title, sub, page)) in items.iter().enumerate() {
                    let item_rect = Rect::from_min_size(
                        pos2(rect.left() + 8.0, nav_start + i as f32 * 66.0),
                        vec2(220.0, 64.0),
                    );
                    let resp = ui.interact(
                        item_rect,
                        ui.id().with(("nav", i)),
                        Sense::click(),
                    );
                    let active = self.page == *page;
                    let hovered = resp.hovered();
                    let p = ui.painter();
                    if active {
                        p.rect_filled(item_rect, Rounding::same(3.0), Color32::from_rgb(0x32, 0x3B, 0x31));
                        p.rect_filled(
                            Rect::from_min_size(
                                pos2(item_rect.left() + 10.0, item_rect.top() + 12.0),
                                vec2(3.0, 40.0),
                            ),
                            Rounding::same(2.0),
                            ui::VERMILION,
                        );
                    } else if hovered {
                        p.rect_filled(item_rect, Rounding::same(3.0), Color32::from_rgb(0x2C, 0x34, 0x2C));
                    }
                    let fg = if active || hovered {
                        Color32::from_rgb(0xFF, 0xF9, 0xEE)
                    } else {
                        Color32::from_rgb(0xD3, 0xD9, 0xCC)
                    };
                    p.text(
                        pos2(item_rect.left() + 20.0, item_rect.top() + 13.0),
                        Align2::LEFT_TOP,
                        *title,
                        ui::serif(16.0),
                        fg,
                    );
                    p.text(
                        pos2(item_rect.left() + 21.0, item_rect.top() + 38.0),
                        Align2::LEFT_TOP,
                        *sub,
                        ui::sans(7.0),
                        fg.gamma_multiply(0.8),
                    );
                    if hovered {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        self.page = *page;
                    }
                }

                // Bottom desktop-tree quick card.
                let box_rect = Rect::from_min_max(
                    pos2(rect.left() + 18.0, rect.bottom() - 40.0 - 82.0),
                    pos2(rect.right() - 18.0, rect.bottom() - 40.0),
                );
                let p = ui.painter();
                p.rect_filled(box_rect, Rounding::same(4.0), Color32::from_rgb(0x2B, 0x34, 0x2B));
                p.rect_stroke(
                    box_rect,
                    Rounding::same(4.0),
                    Stroke::new(1.0_f32, Color32::from_rgb(0x3C, 0x46, 0x3B)),
                );
                p.text(
                    pos2(box_rect.left() + 12.0, box_rect.top() + 10.0),
                    Align2::LEFT_TOP,
                    "桌面小树",
                    ui::sans(10.0),
                    ui::DARK_HIGHLIGHT,
                );
                p.circle_filled(
                    pos2(box_rect.right() - 14.0, box_rect.top() + 16.0),
                    3.0,
                    ui::MOSS,
                );
                p.text(
                    pos2(box_rect.left() + 12.0, box_rect.top() + 28.0),
                    Align2::LEFT_TOP,
                    "把一株树留在桌面一角",
                    ui::sans(9.0),
                    ui::DARK_SECONDARY,
                );
                let pin_rect = Rect::from_min_max(
                    pos2(box_rect.left() + 6.0, box_rect.bottom() - 30.0),
                    pos2(box_rect.left() + 96.0, box_rect.bottom() - 4.0),
                );
                let pin_resp = ui.interact(pin_rect, ui.id().with("side-pin"), Sense::click());
                if pin_resp.hovered() {
                    p.rect_filled(pin_rect, Rounding::same(3.0), Color32::from_rgb(0x3C, 0x46, 0x3B));
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                p.text(
                    pin_rect.center(),
                    Align2::CENTER_CENTER,
                    "固定 / 收起",
                    ui::sans(11.0),
                    ui::DARK_GOLD,
                );
                if pin_resp.clicked() {
                    self.toggle_desktop_visible();
                }

                ui.painter().text(
                    pos2(rect.left() + 20.0, rect.bottom() - 14.0),
                    Align2::LEFT_BOTTOM,
                    "K Y O T O   F O C U S   L M G   0 . 4  ·  K Y O T O",
                    ui::sans(7.0),
                    Color32::from_rgb(0x95, 0xA0, 0x92),
                );
            });
    }

    // ------------------------------------------------------------------
    // Home page
    // ------------------------------------------------------------------

    fn home_ui(&mut self, ui: &mut Ui) {
        let today = model::today_label();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui::label(ui, "一 樹", ui::sans(10.0), ui::VERMILION);
                ui.add_space(6.0);
                ui.with_layout(Layout::left_to_right(Align::Max), |ui| {
                    ui::label(ui, "今日も、一樹。", ui::serif(28.0), ui::INK);
                    ui.add_space(8.0);
                    ui.add_space(4.0);
                    ui::label(ui, "一株树，一段不被打扰的时间。", ui::sans(12.0), ui::MUTED);
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui::button(ui, "図鑑", BtnKind::Secondary, true, None).clicked() {
                    self.page = Page::Guide;
                }
                ui.add_space(14.0);
                ui::label(ui, today, ui::sans(12.0), ui::MUTED);
            });
        });

        if !self.last_interruption.is_empty() {
            ui.add_space(12.0);
            let message = self.last_interruption.clone();
            let mut dismiss = false;
            Frame::none()
                .fill(Color32::from_rgb(0xF6, 0xE6, 0xDF))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xE1, 0xC2, 0xB8)))
                .rounding(Rounding::same(3.0))
                .inner_margin(Margin::symmetric(12.0, 9.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let full_w = ui.available_width();
                    ui.horizontal(|ui| {
                        ui::label(ui, "中断", ui::sans(11.0), ui::VERMILION);
                        ui.add_space(4.0);
                        let msg_w = (full_w - 120.0).max(80.0);
                        ui.allocate_ui_with_layout(
                            vec2(msg_w, 18.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_max_width(msg_w);
                                ui::wrapped_label(
                                    ui,
                                    message,
                                    ui::sans(12.0),
                                    Color32::from_rgb(0x6F, 0x49, 0x3F),
                                );
                            },
                        );
                        if ui::button(ui, "知道了", BtnKind::Quiet, true, None).clicked() {
                            dismiss = true;
                        }
                    });
                });
            if dismiss {
                self.last_interruption.clear();
            }
        }

        ui.add_space(16.0);
        let avail = ui.available_size();
        let gap = 18.0;
        let right_w = 370.0f32.min((avail.x - 280.0 - gap).max(300.0));
        let left_w = (avail.x - right_w - gap).max(200.0);
        let height = avail.y.max(240.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.allocate_ui_with_layout(
                vec2(left_w, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_size(vec2(left_w, height));
                    ui.set_max_width(left_w);
                    self.hero_card(ui, vec2(left_w, height));
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                vec2(right_w, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_size(vec2(right_w, height));
                    ui.set_max_width(right_w);
                    self.home_right(ui, height);
                },
            );
        });
    }

    fn hero_card(&mut self, ui: &mut Ui, size: Vec2) {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let ctx = ui.ctx().clone();
        let active = self.is_active();
        let progress = self.view_progress();
        let tree = self.display_tree().clone();
        let stage = model::stage_label(progress);
        let stage_jp = model::stage_japanese(progress);
        let percent = format!("{}%", (progress * 100.0).round() as i32);
        let goal = if active {
            self.active_goal_title()
        } else {
            let g = self.state.settings.goal_title.trim().to_string();
            if g.is_empty() {
                "一段安静的时间".to_string()
            } else {
                g
            }
        };
        let target_label = format!("{} 分钟目标", self.target_minutes());

        let p = ui.painter().with_clip_rect(rect);
        let garden = self.textures.get(&ctx, "generated/ui/garden_dawn.png");
        ui::draw_image_cover(&p, garden, rect, Color32::WHITE);
        ui::paint_vertical_gradient(
            &p,
            rect,
            &[
                (0.0, ui::rgba(0x12, 0x28, 0x20, 0xFF)),
                (0.42, ui::rgba(0x15, 0x33, 0x2A, 0x99)),
                (1.0, ui::rgba(0x10, 0x20, 0x1C, 0xB8)),
            ],
        );

        // Header pills.
        let x0 = rect.left() + 26.0;
        let y0 = rect.top() + 22.0;
        let pill_font = ui::sans(10.0);
        let g1 = p.layout_no_wrap(
            "京都  ·  社寺の木".to_string(),
            pill_font.clone(),
            Color32::from_rgb(0x35, 0x43, 0x35),
        );
        let pill1 = Rect::from_min_size(pos2(x0, y0), g1.size() + vec2(20.0, 10.0));
        p.rect_filled(pill1, Rounding::same(12.0), ui::rgba(0xE8, 0xD5, 0xB7, 0xE8));
        p.galley(
            pos2(pill1.left() + 10.0, pill1.top() + 5.0),
            g1,
            Color32::from_rgb(0x35, 0x43, 0x35),
        );
        let g2 = p.layout_no_wrap(
            stage.to_string(),
            pill_font.clone(),
            Color32::from_rgb(0xED, 0xE6, 0xD5),
        );
        let pill2 = Rect::from_min_size(pos2(pill1.right() + 8.0, y0), g2.size() + vec2(20.0, 10.0));
        p.rect_filled(pill2, Rounding::same(12.0), ui::rgba(0x18, 0x25, 0x1F, 0x9E));
        p.rect_stroke(
            pill2,
            Rounding::same(12.0),
            Stroke::new(1.0_f32, ui::rgba(0xF4, 0xED, 0xDA, 0x44)),
        );
        p.galley(
            pos2(pill2.left() + 10.0, pill2.top() + 5.0),
            g2,
            Color32::from_rgb(0xED, 0xE6, 0xD5),
        );
        let right_x = rect.right() - 26.0;
        let pct_rect = p.text(
            pos2(right_x, y0 + 4.0),
            Align2::RIGHT_TOP,
            &percent,
            ui::serif(15.0),
            ui::DARK_HIGHLIGHT,
        );
        p.text(
            pos2(pct_rect.left() - 10.0, pct_rect.center().y),
            Align2::RIGHT_CENTER,
            tree.tier_label(),
            ui::sans(10.0),
            ui::DARK_GOLD,
        );

        // Bottom info bar.
        let bar_h = 64.0;
        let bar = Rect::from_min_max(
            pos2(rect.left() + 26.0, rect.bottom() - 22.0 - bar_h),
            pos2(rect.right() - 26.0, rect.bottom() - 22.0),
        );
        p.rect_filled(bar, Rounding::same(0.0), ui::rgba(0x11, 0x1C, 0x17, 0xA8));
        let name_rect = p.text(
            pos2(bar.left() + 18.0, bar.top() + 11.0),
            Align2::LEFT_TOP,
            &tree.name_jp,
            ui::serif(23.0),
            Color32::from_rgb(0xF8, 0xF1, 0xE2),
        );
        p.text(
            pos2(name_rect.right() + 10.0, name_rect.bottom() - 1.0),
            Align2::LEFT_BOTTOM,
            &tree.name_zh,
            ui::sans(11.0),
            ui::DARK_SECONDARY,
        );
        let clipped_goal = p.with_clip_rect(Rect::from_min_max(
            pos2(bar.left() + 18.0, bar.top() + 44.0),
            pos2(bar.right() - 110.0, bar.bottom() - 4.0),
        ));
        clipped_goal.text(
            pos2(bar.left() + 18.0, bar.top() + 47.0),
            Align2::LEFT_TOP,
            &goal,
            ui::sans(11.0),
            ui::DARK_SECONDARY,
        );
        p.text(
            pos2(bar.right() - 18.0, bar.top() + 12.0),
            Align2::RIGHT_TOP,
            &target_label,
            ui::sans(10.0),
            ui::DARK_SECONDARY,
        );
        p.text(
            pos2(bar.right() - 18.0, bar.bottom() - 10.0),
            Align2::RIGHT_BOTTOM,
            stage_jp,
            ui::serif(22.0),
            ui::DARK_GOLD,
        );

        // Tree image region.
        let region = Rect::from_min_max(
            pos2(rect.left() + 16.0, pill1.bottom() + 4.0),
            pos2(rect.right() - 16.0, bar.top() - 4.0),
        );
        let cx = region.center().x;
        p.circle_filled(
            pos2(cx, region.bottom() - 30.0 - 130.0),
            130.0,
            ui::rgba(0xDC, 0xE8, 0xC5, 0x0D),
        );
        // A faint moon-like disc sits behind the tree; the oversized "樹"
        // watermark that used to be painted over it was removed because it
        // competed with the plant artwork.
        p.circle_filled(
            pos2(cx, region.bottom() - 48.0 - 95.0),
            95.0,
            ui::rgba(0xF0, 0xE9, 0xD3, 0x0B),
        );

        let image_path = tree.stage_image_path(progress);
        if let Some((tex_id, tex_size)) = self.textures.get(&ctx, &image_path) {
            let scale_tree = if active {
                0.94 + 0.06 * progress
            } else if progress >= 0.99 {
                1.0
            } else {
                0.94
            } as f32;
            let max_w = 330.0f32.min((region.width() - 20.0).max(60.0));
            let max_h = 390.0f32.min((region.height() - 16.0).max(80.0));
            let fit = ui::fit_rect(
                tex_size,
                Rect::from_center_size(
                    pos2(cx, region.bottom() - 26.0 - max_h / 2.0),
                    vec2(max_w, max_h),
                ),
            );
            let scaled_size = fit.size() * scale_tree;
            let scaled = Rect::from_min_size(
                pos2(cx - scaled_size.x / 2.0, fit.bottom() - scaled_size.y),
                scaled_size,
            );
            let elapsed = self.start_instant.elapsed().as_secs_f32();
            let angle = (elapsed / 3.8 * std::f32::consts::TAU).sin() * 0.55_f32.to_radians();
            let (sin, cos) = angle.sin_cos();
            let pivot = pos2(cx, fit.bottom());
            let rot = |pt: Pos2| -> Pos2 {
                let d = pt - pivot;
                pos2(pivot.x + d.x * cos - d.y * sin, pivot.y + d.x * sin + d.y * cos)
            };
            let tl = rot(scaled.left_top());
            let tr = rot(scaled.right_top());
            let bl = rot(scaled.left_bottom());
            let br = rot(scaled.right_bottom());
            let mut mesh = egui::epaint::Mesh::default();
            mesh.texture_id = tex_id;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: tl,
                uv: pos2(0.0, 0.0),
                color: Color32::WHITE,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: tr,
                uv: pos2(1.0, 0.0),
                color: Color32::WHITE,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: bl,
                uv: pos2(0.0, 1.0),
                color: Color32::WHITE,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: br,
                uv: pos2(1.0, 1.0),
                color: Color32::WHITE,
            });
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(2, 1, 3);
            p.add(egui::Shape::mesh(mesh));
        }

        p.rect_stroke(
            rect.shrink(0.5),
            Rounding::same(5.0),
            Stroke::new(1.0_f32, ui::LINE),
        );
    }

    fn home_right(&mut self, ui: &mut Ui, height: f32) {
        let width = ui.available_width();
        let bottom_h = 76.0;
        let scroll_h = (height - bottom_h - 12.0).max(120.0);
        ui.allocate_ui_with_layout(
            vec2(width, scroll_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_min_size(vec2(width, scroll_h));
                ui.set_max_width(width);
                ScrollArea::vertical()
                    .id_salt("home-right-scroll")
                    .auto_shrink([false, false])
                    .max_height(scroll_h)
                    .show(ui, |ui| {
                        ui.set_width((width - 6.0).max(100.0));
                        if self.is_active() {
                            self.active_card(ui);
                        } else {
                            self.setup_card(ui);
                        }
                    });
            },
        );
        ui.add_space(12.0);
        self.blacklist_summary_card(ui, width, bottom_h);
    }

    fn tree_selector(&self, ui: &mut Ui, tree: &TreeSpecies, width: f32) -> Response {
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 64.0), Sense::click());
        let hovered = resp.hovered();
        let p = ui.painter();
        p.rect_filled(
            rect,
            Rounding::same(3.0),
            if hovered {
                Color32::from_rgb(0xF0, 0xE7, 0xD6)
            } else {
                ui::PAPER_LIGHT
            },
        );
        p.rect_stroke(
            rect,
            Rounding::same(3.0),
            Stroke::new(1.0_f32, if hovered { ui::GOLD } else { ui::LINE }),
        );
        let img_box = Rect::from_min_size(pos2(rect.left() + 10.0, rect.top() + 8.0), vec2(42.0, 48.0));
        p.rect_filled(img_box, Rounding::same(3.0), Color32::from_rgb(0xED, 0xE5, 0xD5));
        if let Some(tex) = self.textures.get(ui.ctx(), &tree.tree_image_path()) {
            ui::draw_image_contain(&p.with_clip_rect(img_box), Some(tex), img_box.shrink(2.0), Color32::WHITE);
        }
        p.text(
            pos2(img_box.right() + 10.0, rect.top() + 11.0),
            Align2::LEFT_TOP,
            &tree.name_jp,
            ui::sans(14.0),
            ui::INK,
        );
        p.text(
            pos2(img_box.right() + 10.0, rect.top() + 34.0),
            Align2::LEFT_TOP,
            &tree.name_zh,
            ui::sans(12.0),
            ui::MUTED,
        );
        p.text(
            pos2(rect.right() - 12.0, rect.top() + 11.0),
            Align2::RIGHT_TOP,
            tree.tier_label(),
            ui::sans(10.0),
            ui::hex_color(&tree.accent, ui::MOSS),
        );
        p.text(
            pos2(rect.right() - 12.0, rect.top() + 34.0),
            Align2::RIGHT_TOP,
            "换一株 ›",
            ui::sans(10.0),
            ui::MUTED,
        );
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        resp
    }

    fn setup_card(&mut self, ui: &mut Ui) {
        let tree = self.selected_tree().clone();
        let mut open_picker = false;
        let mut start_now = false;
        ui::card_frame(Margin::symmetric(22.0, 20.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui::label(ui, "SET A QUIET GOAL", ui::sans(10.0), ui::VERMILION);
            ui.add_space(5.0);
            ui::label(ui, "今天，养哪一株？", ui::serif(22.0), ui::INK);
            ui.add_space(12.0);
            let sel_w = ui.available_width();
            if self.tree_selector(ui, &tree, sel_w).clicked() {
                open_picker = true;
            }
            ui.add_space(14.0);
            ui::label(ui, "想完成的事（可选）", ui::sans(12.0), ui::MUTED);
            ui.add_space(6.0);
            let field_w = ui.available_width();
            let resp = ui::text_field(ui, &mut self.goal_input, "", field_w, 44.0, 40);
            if resp.changed() {
                self.state.settings.goal_title = self.goal_input.clone();
                self.store.try_save(&mut self.state);
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui::label(ui, "目标时长", ui::sans(12.0), ui::MUTED);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui::label(ui, " 分", ui::sans(10.0), ui::MUTED);
                    ui::label(
                        ui,
                        self.state.settings.selected_minutes.to_string(),
                        ui::serif(18.0),
                        ui::INK,
                    );
                });
            });
            ui.add_space(2.0);
            let current = self.state.settings.selected_minutes;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
                for (text, minutes) in [
                    ("一盏茶 25", 25),
                    ("半时辰 45", 45),
                    ("一炷香 90", 90),
                    ("半日 180", 180),
                ] {
                    if ui::pill(ui, text, current == minutes).clicked() {
                        self.set_selected_minutes(minutes);
                    }
                }
            });
            let mut minutes = self.state.settings.selected_minutes.clamp(5, 240);
            let slider_w = ui.available_width();
            if ui::slider_step(ui, &mut minutes, 5, 240, 5, slider_w) {
                self.set_selected_minutes(minutes);
            }
            ui.add_space(4.0);
            let validation = self.validation_text();
            ui::wrapped_label(ui, validation, ui::sans(10.0), ui::MUTED);
            ui.add_space(8.0);
            let enabled = self.can_start();
            let start_w = ui.available_width();
            if ui::button(ui, "种下这一株", BtnKind::Primary, enabled, Some(start_w)).clicked()
                && enabled
            {
                start_now = true;
            }
        });
        if open_picker {
            let selected = self.tree_index_by_id(&tree.id);
            self.modal = Some(Modal::TreePicker(TreePickerState {
                query: String::new(),
                selected,
                scroll_to_selected: true,
            }));
        }
        if start_now {
            let ctx = ui.ctx().clone();
            self.start_session(&ctx);
        }
    }

    fn active_card(&mut self, ui: &mut Ui) {
        let stage = model::stage_label(self.progress).to_string();
        let stage_jp = model::stage_japanese(self.progress).to_string();
        let title = self.active_goal_title();
        let remaining = self.remaining_text();
        let progress = self.progress as f32;
        let idle_rule = self.idle_rule_text();
        let pin_text = if self.state.settings.show_desktop_tree {
            "收起桌面树"
        } else {
            "固定到桌面"
        };
        let percent = format!("{}%", (self.progress * 100.0).round() as i32);
        let mut abandon = false;
        let mut pin = false;
        ui::card_frame(Margin::symmetric(22.0, 20.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui::label(ui, "FOCUS IN PROGRESS", ui::sans(10.0), ui::VERMILION);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui::label(ui, stage_jp.clone(), ui::serif(14.0), ui::MOSS);
                });
            });
            ui.add_space(6.0);
            ui::wrapped_label(ui, title, ui::serif(20.0), ui::INK);
            ui.add_space(8.0);
            let rem_w = ui.available_width();
            ui::label(ui, remaining, ui::serif(52.0), ui::INK);
            ui::label(ui, "剩余时间", ui::sans(12.0), ui::MUTED);
            ui.add_space(10.0);
            ui::progress_bar(ui, progress, rem_w, 5.0);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui::label(ui, stage, ui::sans(12.0), ui::MUTED);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui::label(ui, percent, ui::sans(12.0), ui::MUTED);
                });
            });
            ui.add_space(10.0);
            ui::wrapped_label(ui, idle_rule, ui::sans(10.0), ui::MUTED);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui::button(ui, pin_text, BtnKind::Secondary, true, None).clicked() {
                    pin = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui::button(ui, "中断", BtnKind::DangerQuiet, true, None).clicked() {
                        abandon = true;
                    }
                });
            });
        });
        if pin {
            self.toggle_desktop_visible();
        }
        if abandon {
            self.modal = Some(Modal::ConfirmAbandon);
        }
    }

    fn blacklist_summary_card(&mut self, ui: &mut Ui, width: f32, height: f32) {
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let summary = self.blacklist_summary();
        let p = ui.painter();
        p.rect_filled(rect, Rounding::same(5.0), ui::PAPER_LIGHT);
        p.rect_stroke(rect, Rounding::same(5.0), Stroke::new(1.0_f32, ui::LINE));
        let circle = pos2(rect.left() + 16.0 + 14.0, rect.center().y);
        p.circle_filled(circle, 14.0, Color32::from_rgb(0xE9, 0xE1, 0xD0));
        p.text(circle, Align2::CENTER_CENTER, "禁", ui::serif(12.0), ui::VERMILION);
        let text_x = circle.x + 24.0;
        p.text(
            pos2(text_x, rect.top() + 16.0),
            Align2::LEFT_TOP,
            "前台黑名单",
            ui::sans(11.0),
            ui::INK,
        );
        p.text(
            pos2(text_x, rect.top() + 36.0),
            Align2::LEFT_TOP,
            &summary,
            ui::sans(10.0),
            ui::MUTED,
        );
        let btn_rect = Rect::from_center_size(
            pos2(rect.right() - 36.0, rect.center().y),
            vec2(46.0, 30.0),
        );
        let resp = ui.interact(btn_rect, ui.id().with("manage-blacklist"), Sense::click());
        if resp.hovered() {
            p.rect_filled(
                btn_rect,
                Rounding::same(3.0),
                Color32::from_rgb(0xED, 0xE5, 0xD5),
            );
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        p.text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            "管理",
            ui::sans(11.0),
            if resp.hovered() { ui::INK } else { ui::MUTED },
        );
        if resp.clicked() {
            self.page = Page::Settings;
        }
    }

    // ------------------------------------------------------------------
    // Guide page
    // ------------------------------------------------------------------

    fn guide_ui(&mut self, ui: &mut Ui) {
        let progress_text = self.collection_progress_text();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui::label(ui, "図 鑑", ui::sans(10.0), ui::VERMILION);
                ui.add_space(6.0);
                ui.with_layout(Layout::left_to_right(Align::Max), |ui| {
                    ui::label(ui, "京都の木", ui::serif(28.0), ui::INK);
                    ui.add_space(8.0);
                    ui.add_space(4.0);
                    ui::label(ui, "三十二种树，三十二段京都。", ui::sans(12.0), ui::MUTED);
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.vertical(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        ui::label(ui, progress_text, ui::serif(22.0), ui::INK);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        ui::label(ui, "已在森里养成", ui::sans(12.0), ui::MUTED);
                    });
                });
            });
        });

        ui.add_space(18.0);
        let count = match self.guide_tier {
            None => self.trees.len(),
            Some(tier) => self
                .trees
                .iter()
                .filter(|t| t.tier_kind() == tier)
                .count(),
        };
        let mut new_tier = self.guide_tier;
        ui.horizontal(|ui| {
            for (text, tier) in [
                ("全部", None),
                ("常木 · 15分+", Some(0)),
                ("良木 · 30分+", Some(1)),
                ("名木 · 60分+", Some(2)),
                ("神木 · 120分+", Some(3)),
            ] {
                if ui::pill(ui, text, new_tier == tier).clicked() {
                    new_tier = tier;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui::label(ui, format!("{count} 株"), ui::sans(12.0), ui::MUTED);
            });
        });
        if new_tier != self.guide_tier {
            self.guide_tier = new_tier;
        }
        ui.add_space(10.0);

        let tier = self.guide_tier;
        let indices: Vec<usize> = self
            .trees
            .iter()
            .enumerate()
            .filter(|(_, t)| tier.is_none() || Some(t.tier_kind()) == tier)
            .map(|(i, _)| i)
            .collect();
        let gap = 10.0f32;
        let avail_w = (ui.available_width() - 8.0).max(220.0);
        let cols = (((avail_w + gap) / (204.0 + gap)).floor() as usize).max(1);
        ScrollArea::vertical()
            .id_salt("guide-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for chunk in indices.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(gap, 0.0);
                        for &idx in chunk {
                            if self.guide_card(ui, idx).clicked() {
                                self.modal = Some(Modal::TreeDetail { tree_idx: idx });
                            }
                        }
                    });
                    ui.add_space(gap);
                }
            });
    }

    fn guide_card(&self, ui: &mut Ui, idx: usize) -> Response {
        let tree = &self.trees[idx];
        let accent = ui::hex_color(&tree.accent, ui::MOSS);
        let (rect, resp) = ui.allocate_exact_size(vec2(204.0, 286.0), Sense::click());
        let hovered = resp.hovered();
        let p = ui.painter();
        p.rect_filled(
            rect,
            Rounding::same(5.0),
            if hovered {
                Color32::from_rgb(0xFF, 0xFC, 0xF4)
            } else {
                ui::PAPER_LIGHT
            },
        );
        p.rect_stroke(
            rect,
            Rounding::same(5.0),
            Stroke::new(1.0_f32, if hovered { ui::GOLD } else { ui::LINE }),
        );
        let content = rect.shrink(14.0);
        let img_box = Rect::from_min_max(content.min, pos2(content.right(), content.top() + 124.0));
        p.rect_filled(img_box, Rounding::same(3.0), Color32::from_rgb(0xEF, 0xE7, 0xD6));
        let clipped = p.with_clip_rect(img_box);
        clipped.circle_filled(
            pos2(img_box.center().x, img_box.top() + 57.0),
            48.0,
            ui::rgba(0xFF, 0xFF, 0xFF, 0x55),
        );
        if let Some(tex) = self.textures.get(ui.ctx(), &tree.tree_image_path()) {
            ui::draw_image_contain(
                &clipped,
                Some(tex),
                img_box.shrink2(vec2(12.0, 5.0)),
                Color32::WHITE,
            );
        }
        let badge_text = tree.tier_label();
        let g = p.layout_no_wrap(
            badge_text.to_string(),
            ui::sans(9.0),
            Color32::from_rgb(0xFF, 0xFA, 0xF0),
        );
        let badge = Rect::from_min_size(
            pos2(img_box.left() + 7.0, img_box.top() + 7.0),
            g.size() + vec2(14.0, 6.0),
        );
        p.rect_filled(badge, Rounding::same(9.0), accent);
        p.galley(
            pos2(badge.left() + 7.0, badge.top() + 3.0),
            g,
            Color32::from_rgb(0xFF, 0xFA, 0xF0),
        );

        let name_y = img_box.bottom() + 10.0;
        p.text(
            pos2(content.left(), name_y),
            Align2::LEFT_TOP,
            &tree.name_jp,
            ui::serif(16.0),
            ui::INK,
        );
        p.text(
            pos2(content.left(), name_y + 24.0),
            Align2::LEFT_TOP,
            &tree.name_zh,
            ui::sans(12.0),
            ui::MUTED,
        );

        let desc_rect = Rect::from_min_max(
            pos2(content.left(), name_y + 48.0),
            pos2(content.right(), content.bottom() - 24.0),
        );
        let gdesc = p.layout(
            tree.description.clone(),
            ui::sans(10.0),
            Color32::from_rgb(0x6D, 0x6A, 0x5F),
            desc_rect.width(),
        );
        p.with_clip_rect(desc_rect).galley(
            desc_rect.min,
            gdesc,
            Color32::from_rgb(0x6D, 0x6A, 0x5F),
        );

        let habitat_clip = Rect::from_min_max(
            pos2(content.left(), content.bottom() - 24.0),
            pos2(content.right() - 32.0, content.bottom()),
        );
        p.with_clip_rect(habitat_clip).text(
            pos2(content.left(), content.bottom() - 6.0),
            Align2::LEFT_BOTTOM,
            &tree.habitat,
            ui::sans(9.0),
            ui::MUTED,
        );
        p.text(
            pos2(content.right(), content.bottom() - 6.0),
            Align2::RIGHT_BOTTOM,
            &tree.season,
            ui::serif(11.0),
            accent,
        );
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        resp
    }

    // ------------------------------------------------------------------
    // Forest page
    // ------------------------------------------------------------------

    fn forest_ui(&mut self, ui: &mut Ui) {
        let today = model::today_label();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui::label(ui, "森 歴", ui::sans(10.0), ui::VERMILION);
                ui.add_space(6.0);
                ui.with_layout(Layout::left_to_right(Align::Max), |ui| {
                    ui::label(ui, "森の記録", ui::serif(28.0), ui::INK);
                    ui.add_space(8.0);
                    ui.add_space(4.0);
                    ui::label(ui, "每一次坐定，都会留下年轮。", ui::sans(12.0), ui::MUTED);
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui::label(ui, today, ui::sans(12.0), ui::MUTED);
            });
        });
        ui.add_space(20.0);

        let stats = [
            ("成树", self.state.completed_count().to_string(), " 株".to_string()),
            ("完成专注", self.state.completed_minutes().to_string(), " 分".to_string()),
            ("今日专注", self.state.today_minutes().to_string(), " 分".to_string()),
            (
                "图鉴收集",
                self.state.collected_tree_count().to_string(),
                format!(" / {}", self.trees.len()),
            ),
        ];
        let total_w = ui.available_width();
        let gap = 10.0f32;
        let card_w = ((total_w - gap * 3.0) / 4.0).max(120.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, 0.0);
            for (label_text, value, suffix) in &stats {
                let (rect, _) = ui.allocate_exact_size(vec2(card_w, 88.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(rect, Rounding::same(5.0), ui::PAPER_LIGHT);
                p.rect_stroke(rect, Rounding::same(5.0), Stroke::new(1.0_f32, ui::LINE));
                p.text(
                    pos2(rect.left() + 18.0, rect.top() + 15.0),
                    Align2::LEFT_TOP,
                    *label_text,
                    ui::sans(12.0),
                    ui::MUTED,
                );
                let vrect = p.text(
                    pos2(rect.left() + 18.0, rect.top() + 44.0),
                    Align2::LEFT_TOP,
                    value,
                    ui::serif(28.0),
                    ui::INK,
                );
                p.text(
                    pos2(vrect.right() + 3.0, vrect.bottom() - 5.0),
                    Align2::LEFT_BOTTOM,
                    suffix,
                    ui::sans(10.0),
                    ui::MUTED,
                );
            }
        });
        ui.add_space(14.0);

        let total_h = ui.available_height().max(160.0);
        let total_w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(total_w, total_h), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, Rounding::same(5.0), ui::PAPER_LIGHT);
        p.rect_stroke(rect, Rounding::same(5.0), Stroke::new(1.0_f32, ui::LINE));
        let header_h = 50.0;
        p.text(
            pos2(rect.left() + 20.0, rect.top() + header_h / 2.0),
            Align2::LEFT_CENTER,
            "最近的树",
            ui::serif(16.0),
            ui::INK,
        );
        p.text(
            pos2(rect.right() - 20.0, rect.top() + header_h / 2.0),
            Align2::RIGHT_CENTER,
            "完成与中断都会留在这里",
            ui::sans(12.0),
            ui::MUTED,
        );
        p.line_segment(
            [
                pos2(rect.left(), rect.top() + header_h),
                pos2(rect.right(), rect.top() + header_h),
            ],
            Stroke::new(1.0_f32, ui::LINE),
        );
        let body = Rect::from_min_max(
            pos2(rect.left() + 1.0, rect.top() + header_h + 1.0),
            pos2(rect.right() - 1.0, rect.bottom() - 1.0),
        );
        let mut order: Vec<usize> = (0..self.state.records.len()).collect();
        order.sort_by(|&a, &b| {
            self.state.records[b]
                .ended_utc
                .cmp(&self.state.records[a].ended_utc)
        });
        if order.is_empty() {
            p.text(
                pos2(body.center().x, body.center().y - 12.0),
                Align2::CENTER_CENTER,
                "まだ、空の森",
                ui::serif(26.0),
                Color32::from_rgb(0xA3, 0x9A, 0x88),
            );
            p.text(
                pos2(body.center().x, body.center().y + 20.0),
                Align2::CENTER_CENTER,
                "完成第一次专注后，第一株树会出现在这里。",
                ui::sans(12.0),
                ui::MUTED,
            );
        } else {
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(body)
                    .id_salt("forest-body")
                    .layout(Layout::top_down(Align::Min)),
            );
            ScrollArea::vertical()
                .id_salt("forest-scroll")
                .auto_shrink([false, false])
                .show(&mut child, |ui| {
                    for &idx in &order {
                        let rec = &self.state.records[idx];
                        let tree = self.tree_by_id(&rec.tree_id);
                        let row_w = ui.available_width();
                        let (row_rect, _) = ui.allocate_exact_size(vec2(row_w, 82.0), Sense::hover());
                        let p = ui.painter();
                        p.line_segment(
                            [
                                pos2(row_rect.left() + 20.0, row_rect.bottom() - 0.5),
                                pos2(row_rect.right() - 20.0, row_rect.bottom() - 0.5),
                            ],
                            Stroke::new(1.0_f32, ui::LINE),
                        );
                        let x0 = row_rect.left() + 20.0;
                        let local = rec.ended_utc.with_timezone(&Local);
                        p.text(
                            pos2(x0, row_rect.top() + 18.0),
                            Align2::LEFT_TOP,
                            local.format("%m.%d").to_string(),
                            ui::serif(16.0),
                            ui::INK,
                        );
                        p.text(
                            pos2(x0, row_rect.top() + 45.0),
                            Align2::LEFT_TOP,
                            local.format("%H:%M").to_string(),
                            ui::sans(9.0),
                            ui::MUTED,
                        );
                        let img_box = Rect::from_center_size(
                            pos2(x0 + 58.0 + 36.0, row_rect.center().y),
                            vec2(50.0, 58.0),
                        );
                        p.rect_filled(img_box, Rounding::same(3.0), Color32::from_rgb(0xEE, 0xE6, 0xD7));
                        if let Some(t) = tree {
                            if let Some(tex) = self.textures.get(ui.ctx(), &t.tree_image_path()) {
                                ui::draw_image_contain(
                                    &p.with_clip_rect(img_box),
                                    Some(tex),
                                    img_box.shrink(3.0),
                                    Color32::WHITE,
                                );
                            }
                        }
                        let text_x = x0 + 58.0 + 72.0 + 8.0;
                        let outcome_w = 80.0;
                        let minutes_w = 150.0;
                        let minutes_left = row_rect.right() - 20.0 - outcome_w - 10.0 - minutes_w;
                        let text_rect = Rect::from_min_max(
                            pos2(text_x, row_rect.top() + 8.0),
                            pos2((minutes_left - 14.0).max(text_x + 40.0), row_rect.bottom() - 6.0),
                        );
                        let clipped = p.with_clip_rect(text_rect);
                        let name = tree.map(|t| t.name_jp.as_str()).unwrap_or("未知の木");
                        let name_rect = clipped.text(
                            pos2(text_x, row_rect.top() + 12.0),
                            Align2::LEFT_TOP,
                            name,
                            ui::serif(15.0),
                            ui::INK,
                        );
                        if let Some(t) = tree {
                            clipped.text(
                                pos2(name_rect.right() + 8.0, name_rect.bottom() - 2.0),
                                Align2::LEFT_BOTTOM,
                                t.tier_label(),
                                ui::sans(9.0),
                                ui::hex_color(&t.accent, ui::MOSS),
                            );
                        }
                        let goal = if rec.goal_title.trim().is_empty() {
                            "一段安静的时间"
                        } else {
                            rec.goal_title.trim()
                        };
                        clipped.text(
                            pos2(text_x, row_rect.top() + 35.0),
                            Align2::LEFT_TOP,
                            goal,
                            ui::sans(10.0),
                            ui::MUTED,
                        );
                        let detail = if rec.outcome == SessionOutcome::Completed {
                            "这一株已收进森里。"
                        } else {
                            rec.reason.as_str()
                        };
                        clipped.text(
                            pos2(text_x, row_rect.top() + 52.0),
                            Align2::LEFT_TOP,
                            detail,
                            ui::sans(9.0),
                            Color32::from_rgb(0x8B, 0x77, 0x6A),
                        );
                        let minutes_text = if rec.elapsed_seconds < 60 {
                            format!("{} 秒", rec.elapsed_seconds)
                        } else {
                            format!("{} 分", rec.elapsed_minutes())
                        };
                        p.text(
                            pos2(minutes_left + minutes_w, row_rect.top() + 19.0),
                            Align2::RIGHT_TOP,
                            minutes_text,
                            ui::serif(17.0),
                            ui::INK,
                        );
                        p.text(
                            pos2(minutes_left + minutes_w, row_rect.top() + 47.0),
                            Align2::RIGHT_TOP,
                            format!("目标 {} 分", rec.target_minutes),
                            ui::sans(9.0),
                            ui::MUTED,
                        );
                        let (olabel, ocolor) = match rec.outcome {
                            SessionOutcome::Completed => ("成树", Color32::from_rgb(0x55, 0x73, 0x5B)),
                            SessionOutcome::Interrupted => ("中断", Color32::from_rgb(0xB1, 0x4C, 0x39)),
                            SessionOutcome::Abandoned => ("舍去", Color32::from_rgb(0x8A, 0x82, 0x74)),
                        };
                        let g = p.layout_no_wrap(olabel.to_string(), ui::sans(9.0), ocolor);
                        let pill_rect = Rect::from_center_size(
                            pos2(row_rect.right() - 20.0 - outcome_w / 2.0, row_rect.center().y),
                            g.size() + vec2(16.0, 8.0),
                        );
                        p.rect_filled(pill_rect, Rounding::same(10.0), Color32::from_rgb(0xF1, 0xEA, 0xDC));
                        p.galley(
                            pos2(
                                pill_rect.center().x - g.size().x / 2.0,
                                pill_rect.center().y - g.size().y / 2.0,
                            ),
                            g,
                            ocolor,
                        );
                    }
                });
        }
    }

    // ------------------------------------------------------------------
    // Settings page
    // ------------------------------------------------------------------

    fn settings_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui::label(ui, "設 定", ui::sans(10.0), ui::VERMILION);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui::label(ui, "守则与桌面", ui::serif(28.0), ui::INK);
                    ui.add_space(8.0);
                    ui.add_space(4.0);
                    ui::label(
                        ui,
                        "只在你开始专注后检查，从不锁住任何应用。",
                        ui::sans(12.0),
                        ui::MUTED,
                    );
                });
            });
        });
        ui.add_space(16.0);
        let width = ui.available_width();
        ScrollArea::vertical()
            .id_salt("settings-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width((width - 6.0).max(300.0));
                self.blacklist_card(ui);
                ui.add_space(12.0);
                let col_gap = 12.0f32;
                let col_w = ((ui.available_width() - col_gap) / 2.0).max(150.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.allocate_ui_with_layout(
                        vec2(col_w, 200.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_min_size(vec2(col_w, 200.0));
                            ui.set_max_width(col_w);
                            self.idle_rules_card(ui);
                        },
                    );
                    ui.add_space(col_gap);
                    ui.allocate_ui_with_layout(
                        vec2(col_w, 200.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_min_size(vec2(col_w, 200.0));
                            ui.set_max_width(col_w);
                            self.desktop_card(ui);
                        },
                    );
                });
                ui.add_space(12.0);
                self.local_data_card(ui);
            });
    }

    fn blacklist_card(&mut self, ui: &mut Ui) {
        let enabled = self.state.settings.blacklist_enabled;
        let error_text = self.blacklist_error.clone();
        let mut toggle_enabled: Option<bool> = None;
        let mut add_clicked = false;
        let mut pick_clicked = false;
        let mut remove_item: Option<String> = None;
        let list_len = self.state.settings.blacklist.len();
        ui::card_frame(Margin::symmetric(22.0, 20.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let total_w = ui.available_width();
            ui.horizontal(|ui| {
                let desc_w = (total_w - 180.0).max(140.0);
                ui.allocate_ui_with_layout(
                    vec2(desc_w, 64.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_max_width(desc_w);
                        ui::label(ui, "前台黑名单", ui::serif(20.0), ui::INK);
                        ui.add_space(5.0);
                        ui::wrapped_label(
                            ui,
                            "仅做黑名单。专注计时中，只要名单里的程序来到前台，本次树苗就判定中断。京都专注轻机枪不会关闭、遮挡或锁定它。",
                            ui::sans(12.0),
                            ui::MUTED,
                        );
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if ui::toggle(ui, enabled, "启用检查") {
                        toggle_enabled = Some(!enabled);
                    }
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let row_w = ui.available_width();
                let field_w = (row_w - 248.0).max(120.0);
                let resp = ui::text_field(ui, &mut self.blacklist_input, "", field_w, 40.0, 80);
                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    add_clicked = true;
                }
                if ui::button(ui, "加入", BtnKind::Secondary, true, None).clicked() {
                    add_clicked = true;
                }
                if ui::button(ui, "从运行中的应用选择", BtnKind::Secondary, true, None).clicked() {
                    pick_clicked = true;
                }
            });
            if !error_text.is_empty() {
                ui.add_space(2.0);
                ui::label(ui, error_text, ui::sans(10.0), ui::VERMILION);
            }
            ui.add_space(6.0);
            Frame::none()
                .fill(Color32::from_rgb(0xF6, 0xF0, 0xE3))
                .rounding(Rounding::same(3.0))
                .inner_margin(Margin::same(2.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let list_h = ((list_len as f32) * 36.0).clamp(8.0, 210.0);
                    ScrollArea::vertical()
                        .id_salt("blacklist-scroll")
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let count = self.state.settings.blacklist.len();
                            for i in 0..count {
                                let item = self.state.settings.blacklist[i].clone();
                                let (row_rect, _) = ui
                                    .allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
                                let btn_rect = Rect::from_min_max(
                                    pos2(row_rect.right() - 56.0, row_rect.top() + 4.0),
                                    pos2(row_rect.right() - 4.0, row_rect.bottom() - 4.0),
                                );
                                let resp = ui.interact(
                                    btn_rect,
                                    ui.id().with(("rm-blacklist", i)),
                                    Sense::click(),
                                );
                                let p = ui.painter();
                                p.circle_filled(
                                    pos2(row_rect.left() + 16.0, row_rect.center().y),
                                    3.5,
                                    ui::VERMILION,
                                );
                                p.text(
                                    pos2(row_rect.left() + 30.0, row_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &item,
                                    ui::sans(12.0),
                                    ui::INK,
                                );
                                if resp.hovered() {
                                    p.rect_filled(
                                        btn_rect,
                                        Rounding::same(3.0),
                                        Color32::from_rgb(0xED, 0xE5, 0xD5),
                                    );
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                p.text(
                                    btn_rect.center(),
                                    Align2::CENTER_CENTER,
                                    "移除",
                                    ui::sans(11.0),
                                    if resp.hovered() { ui::INK } else { ui::MUTED },
                                );
                                if resp.clicked() {
                                    remove_item = Some(item);
                                }
                                p.line_segment(
                                    [
                                        pos2(row_rect.left() + 12.0, row_rect.bottom() - 0.5),
                                        pos2(row_rect.right() - 12.0, row_rect.bottom() - 0.5),
                                    ],
                                    Stroke::new(1.0_f32, ui::LINE),
                                );
                            }
                        });
                });
            ui.add_space(6.0);
            ui::label(
                ui,
                "示例：steam.exe、chrome.exe。输入名称时后缀会自动补全。",
                ui::sans(9.0),
                ui::MUTED,
            );
        });
        if let Some(value) = toggle_enabled {
            self.state.settings.blacklist_enabled = value;
            self.store.try_save(&mut self.state);
        }
        if add_clicked {
            let value = self.blacklist_input.trim().to_string();
            match self.add_blacklist(&value) {
                Ok(()) => {
                    self.blacklist_input.clear();
                    self.blacklist_error.clear();
                }
                Err(e) => self.blacklist_error = e,
            }
        }
        if pick_clicked {
            let apps = platform::windowed_apps();
            let selected = apps.first().map(|a| a.process_name.clone());
            self.modal = Some(Modal::ProcessPicker(ProcessPickerState {
                apps,
                query: String::new(),
                selected,
            }));
        }
        if let Some(value) = remove_item {
            self.remove_blacklist(&value);
        }
    }

    fn idle_rules_card(&mut self, ui: &mut Ui) {
        let current = self.state.settings.idle_interrupt_minutes;
        let rule_text = self.idle_rule_text();
        let mut chosen: Option<i32> = None;
        ui::card_frame(Margin::symmetric(22.0, 18.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(164.0);
            ui::label(ui, "中断规则", ui::serif(19.0), ui::INK);
            ui.add_space(5.0);
            ui::wrapped_label(
                ui,
                "系统休眠必定中断。也可以设定连续无操作多久后，视作离开。",
                ui::sans(12.0),
                ui::MUTED,
            );
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
                for (text, value) in [("10 分", 10), ("15 分", 15), ("30 分", 30), ("仅休眠", 0)] {
                    if ui::pill(ui, text, current == value).clicked() {
                        chosen = Some(value);
                    }
                }
            });
            ui.add_space(5.0);
            ui::label(ui, rule_text, ui::sans(10.0), ui::MOSS);
        });
        if let Some(value) = chosen {
            self.set_idle_minutes(value);
        }
    }

    fn desktop_card(&mut self, ui: &mut Ui) {
        let show_tree = self.state.settings.show_desktop_tree;
        let topmost = self.state.settings.desktop_tree_topmost;
        let mut new_visible: Option<bool> = None;
        let mut new_topmost: Option<bool> = None;
        ui::card_frame(Margin::symmetric(22.0, 18.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(164.0);
            ui::label(ui, "桌面小树", ui::serif(19.0), ui::INK);
            ui.add_space(5.0);
            ui::wrapped_label(
                ui,
                "把当前树苗钉在桌面一角。它会显示剩余时间，双击可以回到主窗。",
                ui::sans(12.0),
                ui::MUTED,
            );
            ui.add_space(12.0);
            if ui::toggle(ui, show_tree, "固定到桌面") {
                new_visible = Some(!show_tree);
            }
            ui.add_space(12.0);
            if ui::toggle(ui, topmost, "保持在其他窗口上方") {
                new_topmost = Some(!topmost);
            }
        });
        if let Some(v) = new_visible {
            self.set_desktop_visible(v);
        }
        if let Some(v) = new_topmost {
            self.set_desktop_topmost(v);
        }
    }

    fn local_data_card(&mut self, ui: &mut Ui) {
        let path_text = self.store.data_dir.display().to_string();
        let mut open = false;
        ui::card_frame(Margin::symmetric(22.0, 17.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let btn_space = 150.0;
                let text_w = (ui.available_width() - btn_space).max(140.0);
                ui.allocate_ui_with_layout(
                    vec2(text_w, 80.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_max_width(text_w);
                        ui::label(ui, "本地数据", ui::serif(18.0), ui::INK);
                        ui.add_space(4.0);
                        ui::label(ui, path_text, ui::sans(12.0), ui::MUTED);
                        ui.add_space(6.0);
                        ui::wrapped_label(
                            ui,
                            "所有专注记录与设置只保存在这台电脑。应用不联网、不上传行为记录。",
                            ui::sans(9.0),
                            ui::MUTED,
                        );
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui::button(ui, "打开数据目录", BtnKind::Secondary, true, None).clicked() {
                        open = true;
                    }
                });
            });
        });
        if open {
            platform::open_path(&self.store.data_dir);
        }
    }

    // ------------------------------------------------------------------
    // Modals
    // ------------------------------------------------------------------

    fn modal_ui(&mut self, ctx: &Context) {
        let Some(mut modal) = self.modal.take() else {
            return;
        };
        let screen = ctx.screen_rect();
        let mut keep = true;
        egui::Area::new(Id::new("kyoto-modal-layer"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (back_rect, _back) =
                    ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    back_rect,
                    Rounding::same(0.0),
                    ui::rgba(0x10, 0x14, 0x10, 0x78),
                );
                let desired: Vec2 = match &modal {
                    Modal::TreePicker(_) => vec2(940.0, 640.0),
                    Modal::TreeDetail { .. } => vec2(740.0, 550.0),
                    Modal::ProcessPicker(_) => vec2(600.0, 520.0),
                    Modal::Outcome(_) => vec2(500.0, 600.0),
                    Modal::ConfirmAbandon | Modal::ConfirmExit => vec2(430.0, 220.0),
                };
                let size = vec2(
                    desired.x.min(screen.width() - 40.0),
                    desired.y.min(screen.height() - 40.0),
                );
                let card_rect = Rect::from_center_size(screen.center(), size);
                ui.painter().rect_filled(
                    card_rect.expand(3.0).translate(vec2(0.0, 7.0)),
                    Rounding::same(9.0),
                    ui::rgba(0x0D, 0x11, 0x0E, 0x50),
                );
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .max_rect(card_rect)
                        .id_salt("kyoto-modal-card")
                        .layout(Layout::top_down(Align::Min)),
                );
                keep = match &mut modal {
                    Modal::TreePicker(st) => self.tree_picker_ui(&mut child, st),
                    Modal::TreeDetail { tree_idx } => self.tree_detail_ui(&mut child, *tree_idx),
                    Modal::ProcessPicker(st) => self.process_picker_ui(&mut child, st),
                    Modal::Outcome(rec) => self.outcome_ui(&mut child, rec),
                    Modal::ConfirmAbandon => self.confirm_ui(
                        &mut child,
                        "结束本次专注？",
                        "当前树不会进入森林。",
                        "结束",
                        ConfirmKind::Abandon,
                    ),
                    Modal::ConfirmExit => self.confirm_ui(
                        &mut child,
                        "退出京都专注轻机枪",
                        "本次专注还没有完成。退出程序会将它判定为中断，确定退出吗？",
                        "退出",
                        ConfirmKind::Exit,
                    ),
                };
                if keep && ctx.input(|i| i.key_pressed(Key::Escape)) {
                    keep = false;
                }
            });
        if keep {
            self.modal = Some(modal);
        }
    }

    fn tree_picker_ui(&mut self, ui: &mut Ui, st: &mut TreePickerState) -> bool {
        let rect = ui.max_rect();
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, Rounding::same(7.0), ui::PAPER);
        let top_h = 56.0;
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), top_h));
        p.rect_filled(
            top,
            Rounding {
                nw: 7.0,
                ne: 7.0,
                sw: 0.0,
                se: 0.0,
            },
            ui::INK,
        );
        p.text(
            pos2(rect.left() + 22.0, top.center().y),
            Align2::LEFT_CENTER,
            "選 樹",
            ui::serif(17.0),
            Color32::from_rgb(0xF5, 0xEE, 0xDD),
        );
        p.text(
            pos2(rect.left() + 92.0, top.center().y + 2.0),
            Align2::LEFT_CENTER,
            "从三十二株京都之木中，固定今天这一株。",
            ui::sans(10.0),
            Color32::from_rgb(0x9D, 0xA6, 0x97),
        );
        let close_rect = Rect::from_center_size(
            pos2(rect.right() - 30.0, top.center().y),
            vec2(38.0, 30.0),
        );
        let close_clicked = ui::close_button(ui, close_rect, "tree-picker-close").clicked();
        p.rect_stroke(
            rect,
            Rounding::same(7.0),
            Stroke::new(1.0_f32, Color32::from_rgb(0x39, 0x3E, 0x35)),
        );

        let body = Rect::from_min_max(
            pos2(rect.left() + 20.0, rect.top() + top_h + 18.0),
            pos2(rect.right() - 20.0, rect.bottom() - 20.0),
        );
        let right_w = 300.0;
        let gap = 18.0;
        let left_w = (body.width() - right_w - gap).max(260.0);

        let query = st.query.trim().to_lowercase();
        let filtered: Vec<usize> = self
            .trees
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                query.is_empty()
                    || t.name_jp.to_lowercase().contains(&query)
                    || t.name_zh.to_lowercase().contains(&query)
                    || t.kana.to_lowercase().contains(&query)
                    || t.scientific.to_lowercase().contains(&query)
                    || t.habitat.to_lowercase().contains(&query)
                    || t.tier_label().contains(&query)
            })
            .map(|(i, _)| i)
            .collect();
        if !filtered.is_empty() && !filtered.contains(&st.selected) {
            st.selected = filtered[0];
        }
        let selected_idx = if filtered.contains(&st.selected) {
            Some(st.selected)
        } else {
            None
        };

        let mut confirmed: Option<usize> = None;
        let mut cancel = false;
        let mut new_selected: Option<usize> = None;

        let left_rect = Rect::from_min_size(body.min, vec2(left_w, body.height()));
        ui.scope_builder(
            UiBuilder::new()
                .id_salt("tree-picker-left")
                .max_rect(left_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_width(left_w);
                let count_text = format!("{} 株", filtered.len());
                ui.horizontal(|ui| {
                    let field_w = (left_w - 68.0).max(120.0);
                    ui::text_field(
                        ui,
                        &mut st.query,
                        "搜索日文名、中文名、学名或地点",
                        field_w,
                        38.0,
                        60,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui::label(ui, count_text, ui::sans(9.0), ui::MUTED);
                    });
                });
                ui.add_space(10.0);
                let list_h = ui.available_height().max(120.0);
                Frame::none()
                    .fill(Color32::from_rgb(0xF8, 0xF3, 0xE8))
                    .stroke(Stroke::new(1.0_f32, ui::LINE))
                    .rounding(Rounding::same(4.0))
                    .inner_margin(Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.set_min_size(vec2((left_w - 18.0).max(100.0), (list_h - 18.0).max(100.0)));
                        ScrollArea::vertical()
                            .id_salt("tree-picker-scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let card_size = vec2(114.0, 145.0);
                                let gap2 = 6.0f32;
                                let inner_w = ui.available_width();
                                let cols = (((inner_w + gap2) / (card_size.x + gap2)).floor() as usize).max(1);
                                for chunk in filtered.chunks(cols) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(gap2, 0.0);
                                        for &idx in chunk {
                                            let tree = &self.trees[idx];
                                            let accent = ui::hex_color(&tree.accent, ui::MOSS);
                                            let (card_rect, resp) = ui.allocate_exact_size(card_size, Sense::click());
                                            let selected = st.selected == idx;
                                            let hovered = resp.hovered();
                                            let cp = ui.painter();
                                            let bg = if selected {
                                                Color32::from_rgb(0xEE, 0xE4, 0xD1)
                                            } else {
                                                Color32::from_rgb(0xFF, 0xFD, 0xF8)
                                            };
                                            let border = if selected {
                                                ui::VERMILION
                                            } else if hovered {
                                                ui::GOLD
                                            } else {
                                                Color32::from_rgb(0xDD, 0xD3, 0xC2)
                                            };
                                            cp.rect_filled(card_rect, Rounding::same(3.0), bg);
                                            cp.rect_stroke(
                                                card_rect,
                                                Rounding::same(3.0),
                                                Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, border),
                                            );
                                            let inner = card_rect.shrink(7.0);
                                            let img_box = Rect::from_min_size(inner.min, vec2(inner.width(), 85.0));
                                            cp.rect_filled(img_box, Rounding::same(2.0), Color32::from_rgb(0xEF, 0xE7, 0xD7));
                                            if let Some(tex) = self.textures.get(ui.ctx(), &tree.tree_image_path()) {
                                                ui::draw_image_contain(
                                                    &cp.with_clip_rect(img_box),
                                                    Some(tex),
                                                    img_box.shrink2(vec2(7.0, 3.0)),
                                                    Color32::WHITE,
                                                );
                                            }
                                            cp.text(
                                                pos2(inner.center().x, img_box.bottom() + 8.0),
                                                Align2::CENTER_TOP,
                                                &tree.name_jp,
                                                ui::serif(13.0),
                                                ui::INK,
                                            );
                                            cp.text(
                                                pos2(inner.center().x, img_box.bottom() + 27.0),
                                                Align2::CENTER_TOP,
                                                &tree.name_zh,
                                                ui::sans(9.0),
                                                ui::MUTED,
                                            );
                                            cp.text(
                                                pos2(inner.center().x, img_box.bottom() + 42.0),
                                                Align2::CENTER_TOP,
                                                tree.tier_label(),
                                                ui::sans(8.0),
                                                accent,
                                            );
                                            if hovered {
                                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                            }
                                            if resp.clicked() {
                                                new_selected = Some(idx);
                                            }
                                            if resp.double_clicked() {
                                                confirmed = Some(idx);
                                            }
                                            if st.scroll_to_selected && idx == st.selected {
                                                resp.scroll_to_me(Some(Align::Center));
                                            }
                                        }
                                    });
                                    ui.add_space(gap2);
                                }
                            });
                    });
            },
        );
        if let Some(idx) = new_selected {
            st.selected = idx;
        }
        if st.scroll_to_selected {
            st.scroll_to_selected = false;
        }

        let right_rect = Rect::from_min_size(
            pos2(body.left() + left_w + gap, body.min.y),
            vec2(right_w, body.height()),
        );
        ui.scope_builder(
            UiBuilder::new()
                .id_salt("tree-picker-right")
                .max_rect(right_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui::card_frame(Margin::symmetric(20.0, 16.0)).show(ui, |ui| {
                    ui.set_min_size(vec2((right_w - 40.0).max(100.0), (body.height() - 34.0).max(100.0)));
                    ui.set_max_width((right_w - 40.0).max(100.0));
                    if let Some(idx) = selected_idx {
                        let tree = self.trees[idx].clone();
                        let accent = ui::hex_color(&tree.accent, ui::MOSS);
                        let img_w = ui.available_width();
                        let (img_rect, _) = ui.allocate_exact_size(vec2(img_w, 205.0), Sense::hover());
                        let ip = ui.painter();
                        ip.rect_filled(img_rect, Rounding::same(3.0), Color32::from_rgb(0xEC, 0xE4, 0xD4));
                        if let Some(tex) = self.textures.get(ui.ctx(), &tree.tree_image_path()) {
                            ui::draw_image_contain(
                                &ip.with_clip_rect(img_rect),
                                Some(tex),
                                img_rect.shrink2(vec2(15.0, 8.0)),
                                Color32::WHITE,
                            );
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui::label(ui, tree.name_jp.clone(), ui::serif(24.0), ui::INK);
                            ui.add_space(2.0);
                            let text = tree.tier_label();
                            let g = ui
                                .painter()
                                .layout_no_wrap(text.to_string(), ui::sans(9.0), ui::CREAM);
                            let (badge_rect, _) = ui.allocate_exact_size(g.size() + vec2(16.0, 6.0), Sense::hover());
                            let bp = ui.painter();
                            bp.rect_filled(badge_rect, Rounding::same(9.0), accent);
                            bp.galley(pos2(badge_rect.left() + 8.0, badge_rect.top() + 3.0), g, ui::CREAM);
                        });
                        ui::label(ui, tree.kana.clone(), ui::sans(10.0), ui::MUTED);
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(tree.scientific.clone())
                                    .font(ui::serif(11.0))
                                    .italics()
                                    .color(Color32::from_rgb(0x77, 0x76, 0x6B)),
                            )
                            .selectable(false),
                        );
                        ui.add_space(8.0);
                        ui::wrapped_label(ui, tree.description.clone(), ui::sans(11.0), Color32::from_rgb(0x55, 0x56, 0x4F));
                        ui.add_space(8.0);
                        ui::label(
                            ui,
                            format!("{}  ·  {}", tree.habitat, tree.season),
                            ui::sans(9.0),
                            ui::MUTED,
                        );
                        ui.add_space(4.0);
                        ui::label(ui, tree.minimum_label(), ui::sans(9.0), ui::VERMILION);
                        ui.add_space(8.0);
                        let row_w = ui.available_width();
                        ui.horizontal(|ui| {
                            if ui::button(ui, "选这一株", BtnKind::Primary, true, Some((row_w - 70.0).max(80.0))).clicked() {
                                confirmed = Some(idx);
                            }
                            if ui::button(ui, "取消", BtnKind::Quiet, true, None).clicked() {
                                cancel = true;
                            }
                        });
                    } else {
                        ui.add_space(12.0);
                        ui::label(ui, "没有符合条件的树。", ui::sans(12.0), ui::MUTED);
                        ui.add_space(8.0);
                        if ui::button(ui, "取消", BtnKind::Quiet, true, None).clicked() {
                            cancel = true;
                        }
                    }
                });
            },
        );

        if close_clicked || cancel {
            return false;
        }
        if let Some(idx) = confirmed {
            self.set_selected_tree(idx);
            self.page = Page::Home;
            return false;
        }
        true
    }

    fn tree_detail_ui(&mut self, ui: &mut Ui, tree_idx: usize) -> bool {
        if tree_idx >= self.trees.len() {
            return false;
        }
        let tree = self.trees[tree_idx].clone();
        let active = self.is_active();
        let rect = ui.max_rect();
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, Rounding::same(7.0), ui::PAPER);
        let top_h = 52.0;
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), top_h));
        p.rect_filled(
            top,
            Rounding { nw: 7.0, ne: 7.0, sw: 0.0, se: 0.0 },
            ui::INK,
        );
        p.text(
            pos2(rect.left() + 20.0, top.center().y),
            Align2::LEFT_CENTER,
            "樹 之 図 鑑",
            ui::serif(15.0),
            Color32::from_rgb(0xF5, 0xEE, 0xDD),
        );
        p.text(
            pos2(rect.left() + 118.0, top.center().y + 1.0),
            Align2::LEFT_CENTER,
            &tree.scientific,
            ui::serif(10.0),
            Color32::from_rgb(0x9B, 0xA4, 0x93),
        );
        let close_rect = Rect::from_center_size(pos2(rect.right() - 30.0, top.center().y), vec2(38.0, 30.0));
        let mut closed = ui::close_button(ui, close_rect, "tree-detail-close").clicked();
        p.rect_stroke(rect, Rounding::same(7.0), Stroke::new(1.0_f32, Color32::from_rgb(0x39, 0x3E, 0x35)));

        let body = Rect::from_min_max(
            pos2(rect.left() + 24.0, rect.top() + top_h + 18.0),
            pos2(rect.right() - 24.0, rect.bottom() - 20.0),
        );
        let img_w = 290.0f32.min(body.width() * 0.45);
        let img_panel = Rect::from_min_size(body.min, vec2(img_w, body.height()));
        p.rect_filled(img_panel, Rounding::same(4.0), Color32::from_rgb(0xEC, 0xE4, 0xD3));
        let accent = ui::hex_color(&tree.accent, ui::MOSS);
        {
            let clipped = p.with_clip_rect(img_panel);
            clipped.circle_filled(
                pos2(img_panel.center().x, img_panel.center().y - 10.0),
                (img_w * 0.42).min(120.0),
                ui::rgba(0xFF, 0xFF, 0xFF, 0x48),
            );
            if let Some(tex) = self.textures.get(ui.ctx(), &tree.tree_image_path()) {
                ui::draw_image_contain(&clipped, Some(tex), img_panel.shrink2(vec2(22.0, 15.0)), Color32::WHITE);
            }
        }
        // Tier badge (Japanese label) top-left of the image panel.
        let jp = tree.tier_japanese();
        let g = p.layout_no_wrap(jp.to_string(), ui::serif(10.0), ui::CREAM);
        let badge = Rect::from_min_size(
            pos2(img_panel.left() + 12.0, img_panel.top() + 12.0),
            g.size() + vec2(18.0, 8.0),
        );
        p.rect_filled(badge, Rounding::same(10.0), accent);
        p.galley(pos2(badge.left() + 9.0, badge.top() + 4.0), g, ui::CREAM);

        let mut select_clicked = false;
        let right_rect = Rect::from_min_max(
            pos2(img_panel.right() + 26.0, body.min.y),
            body.max,
        );
        ui.scope_builder(
            UiBuilder::new()
                .id_salt("tree-detail-right")
                .max_rect(right_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_width(right_rect.width());
                ui.horizontal(|ui| {
                    ui::label(ui, tree.name_jp.clone(), ui::serif(32.0), ui::INK);
                    ui.add_space(4.0);
                    let text = tree.tier_label();
                    let g = ui.painter().layout_no_wrap(text.to_string(), ui::sans(9.0), ui::CREAM);
                    let (badge_rect, _) = ui.allocate_exact_size(g.size() + vec2(16.0, 6.0), Sense::hover());
                    let bp = ui.painter();
                    bp.rect_filled(badge_rect, Rounding::same(9.0), accent);
                    bp.galley(pos2(badge_rect.left() + 8.0, badge_rect.top() + 3.0), g, ui::CREAM);
                });
                ui::label(ui, tree.kana.clone(), ui::sans(11.0), ui::MUTED);
                ui.add_space(4.0);
                ui::label(ui, tree.name_zh.clone(), ui::sans(14.0), ui::INK);
                ui.add_space(14.0);
                ui::label(ui, "图鉴", ui::sans(10.0), ui::VERMILION);
                ui.add_space(6.0);
                ui::wrapped_label(ui, tree.description.clone(), ui::sans(12.0), Color32::from_rgb(0x4F, 0x51, 0x4A));
                ui.add_space(14.0);
                let line_w = ui.available_width();
                let (line_rect, _) = ui.allocate_exact_size(vec2(line_w, 1.0), Sense::hover());
                ui.painter().rect_filled(line_rect, Rounding::same(0.0), ui::LINE);
                ui.add_space(12.0);
                let col_w = (line_w - 12.0) / 2.0;
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(vec2(col_w, 60.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_max_width(col_w);
                        ui::label(ui, "京都常见地点", ui::sans(12.0), ui::MUTED);
                        ui.add_space(4.0);
                        ui::wrapped_label(ui, tree.habitat.clone(), ui::serif(13.0), ui::INK);
                    });
                    ui.add_space(12.0);
                    ui.allocate_ui_with_layout(vec2(col_w, 60.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_max_width(col_w);
                        ui::label(ui, "季节 / 目标档位", ui::sans(12.0), ui::MUTED);
                        ui.add_space(4.0);
                        ui::wrapped_label(
                            ui,
                            format!("{}  ·  {}", tree.season, tree.minimum_label()),
                            ui::serif(13.0),
                            ui::INK,
                        );
                    });
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui::button(ui, "固定为当前树苗", BtnKind::Primary, !active, None).clicked() && !active {
                        select_clicked = true;
                    }
                    ui.add_space(4.0);
                    if active {
                        ui::label(ui, "专注中，结束后才可以换树。", ui::sans(10.0), ui::MUTED);
                    }
                    ui.add_space(4.0);
                    if ui::button(ui, "关闭", BtnKind::Quiet, true, None).clicked() {
                        closed = true;
                    }
                });
            },
        );
        if select_clicked {
            self.set_selected_tree(tree_idx);
            self.page = Page::Home;
            return false;
        }
        !closed
    }

    fn process_picker_ui(&mut self, ui: &mut Ui, st: &mut ProcessPickerState) -> bool {
        let rect = ui.max_rect();
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, Rounding::same(7.0), ui::PAPER);
        let top_h = 52.0;
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), top_h));
        p.rect_filled(top, Rounding { nw: 7.0, ne: 7.0, sw: 0.0, se: 0.0 }, ui::INK);
        p.text(
            pos2(rect.left() + 20.0, top.center().y),
            Align2::LEFT_CENTER,
            "从运行中的应用选择",
            ui::serif(15.0),
            Color32::from_rgb(0xF5, 0xEE, 0xDD),
        );
        let close_rect = Rect::from_center_size(pos2(rect.right() - 30.0, top.center().y), vec2(38.0, 30.0));
        let closed = ui::close_button(ui, close_rect, "process-close").clicked();
        p.rect_stroke(rect, Rounding::same(7.0), Stroke::new(1.0_f32, Color32::from_rgb(0x39, 0x3E, 0x35)));

        let body = Rect::from_min_max(
            pos2(rect.left() + 20.0, rect.top() + top_h + 16.0),
            pos2(rect.right() - 20.0, rect.bottom() - 18.0),
        );
        let mut confirm = false;
        let mut new_selected: Option<String> = None;
        ui.scope_builder(
            UiBuilder::new()
                .id_salt("process-body")
                .max_rect(body)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_width(body.width());
                let field_w = body.width();
                ui::text_field(ui, &mut st.query, "搜索应用", field_w, 38.0, 60);
                ui.add_space(10.0);

                let q = st.query.trim().to_lowercase();
                let filtered: Vec<usize> = st
                    .apps
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| {
                        q.is_empty()
                            || a.process_name.to_lowercase().contains(&q)
                            || a.window_title.to_lowercase().contains(&q)
                    })
                    .map(|(i, _)| i)
                    .collect();
                let selected_visible = st
                    .selected
                    .as_ref()
                    .map(|s| {
                        filtered
                            .iter()
                            .any(|&i| st.apps[i].process_name == *s)
                    })
                    .unwrap_or(false);
                if !selected_visible {
                    // Keep selection in sync with the visible list; an empty
                    // result clears it so the stale hidden app cannot be added.
                    st.selected = filtered
                        .first()
                        .map(|&i| st.apps[i].process_name.clone());
                }

                let list_h = (ui.available_height() - 60.0).max(120.0);
                Frame::none()
                    .fill(Color32::from_rgb(0xF9, 0xF4, 0xE9))
                    .stroke(Stroke::new(1.0_f32, ui::LINE))
                    .rounding(Rounding::same(3.0))
                    .inner_margin(Margin::same(5.0))
                    .show(ui, |ui| {
                        let inner_h = (list_h - 12.0).max(80.0);
                        ui.set_min_size(vec2((body.width() - 12.0).max(100.0), inner_h));
                        ui.set_max_height(inner_h);
                        ScrollArea::vertical()
                            .id_salt("process-scroll")
                            .max_height(inner_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for &idx in &filtered {
                                    let app = &st.apps[idx];
                                    let selected = st.selected.as_deref() == Some(app.process_name.as_str());
                                    let (row_rect, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 40.0),
                                        Sense::click(),
                                    );
                                    let hovered = resp.hovered();
                                    let rp = ui.painter();
                                    if selected {
                                        rp.rect_filled(row_rect, Rounding::same(3.0), Color32::from_rgb(0xEE, 0xE4, 0xD1));
                                    } else if hovered {
                                        rp.rect_filled(row_rect, Rounding::same(3.0), Color32::from_rgb(0xF3, 0xEC, 0xDD));
                                    }
                                    rp.text(
                                        pos2(row_rect.left() + 8.0, row_rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &app.process_name,
                                        ui::sans(12.0),
                                        ui::INK,
                                    );
                                    let title_clip = Rect::from_min_max(
                                        pos2(row_rect.left() + 180.0, row_rect.top()),
                                        pos2(row_rect.right() - 6.0, row_rect.bottom()),
                                    );
                                    rp.with_clip_rect(title_clip).text(
                                        pos2(title_clip.left() + 6.0, row_rect.center().y + 1.0),
                                        Align2::LEFT_CENTER,
                                        &app.window_title,
                                        ui::sans(10.0),
                                        ui::MUTED,
                                    );
                                    if hovered || selected {
                                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                    }
                                    if resp.clicked() {
                                        new_selected = Some(app.process_name.clone());
                                    }
                                    if resp.double_clicked() {
                                        confirm = true;
                                    }
                                }
                            });
                    });
                if let Some(name) = new_selected {
                    st.selected = Some(name);
                }
                ui.add_space(10.0);
                let can_add = st.selected.is_some();
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui::button(ui, "加入黑名单", BtnKind::Primary, can_add, None).clicked()
                            && can_add
                        {
                            confirm = true;
                        }
                        ui.add_space(8.0);
                        ui::label(
                            ui,
                            "只会加入进程名，不会记录窗口标题。",
                            ui::sans(10.0),
                            ui::MUTED,
                        );
                    });
                });
            },
        );
        if closed {
            return false;
        }
        if confirm {
            if let Some(name) = st.selected.clone() {
                // Only add a process that is actually present in the current
                // (possibly filtered) list.
                let q = st.query.trim().to_lowercase();
                let visible = st.apps.iter().any(|a| {
                    a.process_name == name
                        && (q.is_empty()
                            || a.process_name.to_lowercase().contains(&q)
                            || a.window_title.to_lowercase().contains(&q))
                });
                if visible {
                    match self.add_blacklist(&name) {
                        Ok(()) => {
                            self.blacklist_input.clear();
                            self.blacklist_error.clear();
                        }
                        Err(e) => self.blacklist_error = e,
                    }
                }
            }
            return false;
        }
        true
    }

    fn outcome_ui(&mut self, ui: &mut Ui, rec: &FocusRecord) -> bool {
        let rect = ui.max_rect();
        let tree = self.tree_by_id(&rec.tree_id).cloned();
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, Rounding::same(8.0), ui::PAPER);
        if let Some(tex) = self.textures.get(ui.ctx(), "generated/ui/washi.png") {
            ui::draw_image_cover(&p.with_clip_rect(rect), Some(tex), rect, ui::rgba(0xFF, 0xFF, 0xFF, 0x1F));
        }
        p.rect_stroke(rect, Rounding::same(8.0), Stroke::new(1.0_f32, Color32::from_rgb(0x3A, 0x40, 0x37)));

        let inner = rect.shrink2(vec2(24.0, 20.0));
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt("outcome-body")
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        let mut closed = false;
        let (eyebrow, kanji, subtitle, primary_text) = match rec.outcome {
            SessionOutcome::Completed => ("A TREE HAS GROWN", "樹 成", "这一段时间，长成了一株树。", "收下此樹"),
            SessionOutcome::Interrupted => ("THE QUIET WAS BROKEN", "中 断", "这一株没有长成，但时间仍然留下了痕迹。", "知道了"),
            SessionOutcome::Abandoned => ("A CHOICE TO STOP", "舍 去", "你主动结束了这次专注。", "知道了"),
        };
        let has_reason = rec.outcome != SessionOutcome::Completed;
        {
            let (head_rect, _) = child.allocate_exact_size(vec2(child.available_width(), 88.0), Sense::hover());
            let hp = child.painter();
            hp.text(pos2(head_rect.left(), head_rect.top() + 2.0), Align2::LEFT_TOP, eyebrow, ui::sans(10.0), ui::VERMILION);
            hp.text(pos2(head_rect.left(), head_rect.top() + 20.0), Align2::LEFT_TOP, kanji, ui::serif(34.0), ui::INK);
            hp.text(pos2(head_rect.left() + 1.0, head_rect.top() + 68.0), Align2::LEFT_TOP, subtitle, ui::sans(12.0), ui::MUTED);
            let close_rect = Rect::from_center_size(pos2(rect.right() - 24.0 - 19.0, rect.top() + 22.0), vec2(38.0, 30.0));
            if ui::close_button(&mut child, close_rect, "outcome-close").clicked() {
                closed = true;
            }
        }
        let body_w = child.available_width();
        // Reserve room for the info box, optional reason panel, primary button
        // and the vertical spacing between them so nothing overflows the card.
        let reserved = 10.0 + 58.0 + 10.0 + 52.0 + if has_reason { 10.0 + 62.0 } else { 0.0 } + 10.0;
        let panel_h = (child.available_height() - reserved).max(140.0);
        let (panel_rect, _) = child.allocate_exact_size(vec2(body_w, panel_h), Sense::hover());
        {
            let pp = child.painter();
            pp.rect_filled(panel_rect, Rounding::same(5.0), Color32::from_rgb(0xED, 0xE5, 0xD5));
            let clip = pp.with_clip_rect(panel_rect);
            clip.circle_filled(panel_rect.center(), 125.0, ui::rgba(0xFF, 0xFF, 0xFF, 0x42));
            // (The large translucent "樹" backdrop was intentionally removed:
            // the plant artwork should be the only subject of the panel.)
            if let Some(t) = &tree {
                let alpha = match rec.outcome {
                    SessionOutcome::Completed => 255,
                    SessionOutcome::Interrupted => 148,
                    SessionOutcome::Abandoned => 128,
                };
                if let Some(tex) = self.textures.get(ui.ctx(), &t.tree_image_path()) {
                    ui::draw_image_contain(
                        &clip,
                        Some(tex),
                        panel_rect.shrink2(vec2(45.0, 18.0)),
                        Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
                    );
                }
            }
            if rec.outcome == SessionOutcome::Interrupted {
                if let Some(tex) = self.textures.get(ui.ctx(), "generated/ui/interrupted.png") {
                    let mood_box = Rect::from_min_max(
                        pos2(panel_rect.right() - 18.0 - 45.0, panel_rect.bottom() - 15.0 - 56.0),
                        pos2(panel_rect.right() - 18.0, panel_rect.bottom() - 15.0),
                    );
                    ui::draw_image_contain(&clip, Some(tex), mood_box, Color32::WHITE);
                }
            }
        }
        child.add_space(10.0);
        // Info box.
        let (info_rect, _) = child.allocate_exact_size(vec2(body_w, 58.0), Sense::hover());
        {
            let ip = child.painter();
            ip.rect_filled(info_rect, Rounding::same(4.0), ui::PAPER_LIGHT);
            ip.rect_stroke(info_rect, Rounding::same(4.0), Stroke::new(1.0_f32, ui::LINE));
            let name = tree.as_ref().map(|t| t.name_jp.as_str()).unwrap_or("未知の木");
            ip.text(pos2(info_rect.left() + 16.0, info_rect.top() + 10.0), Align2::LEFT_TOP, name, ui::serif(19.0), ui::INK);
            let goal = if rec.goal_title.trim().is_empty() { "一段安静的时间" } else { rec.goal_title.trim() };
            let goal_clip = Rect::from_min_max(
                pos2(info_rect.left() + 16.0, info_rect.top() + 34.0),
                pos2(info_rect.right() - 100.0, info_rect.bottom() - 4.0),
            );
            ip.with_clip_rect(goal_clip).text(pos2(info_rect.left() + 16.0, info_rect.top() + 37.0), Align2::LEFT_TOP, goal, ui::sans(10.0), ui::MUTED);
            let duration = if rec.elapsed_seconds < 60 {
                format!("{} 秒", rec.elapsed_seconds)
            } else {
                format!("{} 分", rec.elapsed_minutes())
            };
            ip.text(pos2(info_rect.right() - 16.0, info_rect.top() + 8.0), Align2::RIGHT_TOP, duration, ui::serif(24.0), ui::INK);
            ip.text(pos2(info_rect.right() - 16.0, info_rect.top() + 38.0), Align2::RIGHT_TOP, format!("目标 {} 分", rec.target_minutes), ui::sans(9.0), ui::MUTED);
        }
        if has_reason {
            child.add_space(10.0);
            Frame::none()
                .fill(Color32::from_rgb(0xF5, 0xE5, 0xDE))
                .rounding(Rounding::same(3.0))
                .inner_margin(Margin::symmetric(11.0, 9.0))
                .show(&mut child, |ui| {
                    ui.set_width(ui.available_width());
                    ui::wrapped_label(ui, rec.reason.clone(), ui::sans(10.0), Color32::from_rgb(0x79, 0x4C, 0x40));
                });
        }
        child.add_space(10.0);
        let bt_w = child.available_width();
        if ui::button(&mut child, primary_text, BtnKind::Primary, true, Some(bt_w)).clicked() {
            closed = true;
        }
        !closed
    }

    fn confirm_ui(
        &mut self,
        ui: &mut Ui,
        title: &str,
        message: &str,
        confirm_text: &str,
        kind: ConfirmKind,
    ) -> bool {
        let rect = ui.max_rect();
        let p = ui.painter();
        p.rect_filled(rect, Rounding::same(7.0), ui::PAPER);
        p.rect_stroke(rect, Rounding::same(7.0), Stroke::new(1.0_f32, Color32::from_rgb(0x39, 0x3E, 0x35)));
        let inner = rect.shrink2(vec2(24.0, 20.0));
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt("confirm-body")
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        ui::label(&mut child, title, ui::serif(20.0), ui::INK);
        child.add_space(8.0);
        ui::wrapped_label(&mut child, message, ui::sans(12.0), ui::MUTED);
        child.add_space(16.0);
        let mut result: Option<bool> = None;
        child.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui::button(ui, confirm_text, BtnKind::Primary, true, None).clicked() {
                    result = Some(true);
                }
                ui.add_space(8.0);
                if ui::button(ui, "取消", BtnKind::Quiet, true, None).clicked() {
                    result = Some(false);
                }
            });
        });
        match result {
            Some(true) => {
                let now = Utc::now();
                match kind {
                    ConfirmKind::Abandon => {
                        if let Some(rec) = self.engine.abandon(&mut self.state, &self.store, now) {
                            self.last_interruption.clear();
                            self.elapsed_seconds = rec.elapsed_seconds;
                            self.remaining_seconds = 0;
                            let target = rec.target_minutes.max(1) as f64 * 60.0;
                            self.progress = (rec.elapsed_seconds as f64 / target).clamp(0.0, 1.0);
                            self.modal = Some(Modal::Outcome(rec));
                        }
                    }
                    ConfirmKind::Exit => {
                        let _ = self.engine.interrupt_for_exit(&mut self.state, &self.store, now);
                        let ctx = ui.ctx().clone();
                        self.exit_now(&ctx);
                    }
                }
                false
            }
            Some(false) => false,
            None => true,
        }
    }

    // ------------------------------------------------------------------
    // Desktop tree viewport
    // ------------------------------------------------------------------

    fn desktop_viewport(&mut self, ctx: &Context) {
        let viewport_id = ViewportId::from_hash_of("kyoto-desktop-tree");
        if !self.state.settings.show_desktop_tree {
            if self.desktop_open_applied {
                ctx.send_viewport_cmd_to(viewport_id, ViewportCommand::Close);
                self.desktop_open_applied = false;
                self.desktop_applied_topmost = None;
            }
            return;
        }
        self.desktop_open_applied = true;

        // The card is rendered as an opaque, borderless floating window. A
        // transparent Glow/wgpu surface is not dependable on Windows (the
        // margin renders black or white depending on the graphics backend),
        // so the card fills the whole window and keeps a soft rounded border.
        let mut builder = ViewportBuilder::default()
            .with_title("桌面小树")
            .with_inner_size([206.0, 278.0])
            .with_min_inner_size([206.0, 278.0])
            .with_max_inner_size([206.0, 278.0])
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false);
        let saved_position = match (
            self.state.settings.desktop_tree_left,
            self.state.settings.desktop_tree_top,
        ) {
            (Some(left), Some(top)) => Some((left, top)),
            _ => None,
        };
        // Positions saved by egui are logical points. Convert the primary
        // monitor's work area and the full virtual desktop from physical
        // pixels using the system (primary monitor) DPI scale.
        let scale = platform::system_dpi_scale();
        let work_area = platform::work_area().map(|(left, top, right, bottom)| {
            (left / scale, top / scale, right / scale, bottom / scale)
        });
        let default_position = |area: (f64, f64, f64, f64)| {
            (
                (area.2 - 206.0 - 28.0).max(area.0),
                (area.3 - 278.0 - 28.0).max(area.1),
            )
        };
        let virtual_area = platform::virtual_screen().map(|(left, top, width, height)| {
            (
                left / scale,
                top / scale,
                (left + width) / scale,
                (top + height) / scale,
            )
        });
        // Restore the last position only when at least 80 px of the card are
        // still inside the virtual desktop (any monitor); otherwise fall back
        // to the bottom-right of the primary work area. This mirrors the
        // original `DesktopTreeWindow.RestorePosition` checks.
        let position = match (saved_position, virtual_area) {
            (Some((left, top)), Some((vl, vt, vr, vb))) => {
                if left >= vl && top >= vt && left <= vr - 80.0 && top <= vb - 80.0 {
                    Some((left, top))
                } else {
                    work_area.map(default_position)
                }
            }
            (Some(pos), None) => Some(pos),
            (None, _) => work_area.map(default_position),
        };
        if let Some((left, top)) = position {
            builder = builder.with_position([left as f32, top as f32]);
        }
        let want_top = self.state.settings.desktop_tree_topmost;
        if want_top {
            builder = builder.with_always_on_top();
        }
        if self.desktop_applied_topmost != Some(want_top) {
            ctx.send_viewport_cmd_to(
                viewport_id,
                ViewportCommand::WindowLevel(if want_top {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                }),
            );
            self.desktop_applied_topmost = Some(want_top);
        }

        let mut signal_open = false;
        let mut signal_unpin = false;
        let mut signal_topmost: Option<bool> = None;
        let mut new_rect: Option<Rect> = None;

        ctx.show_viewport_immediate(viewport_id, builder, |vctx, class| {
            if class != ViewportClass::Immediate {
                return;
            }
            if vctx.input(|i| i.viewport().close_requested()) {
                signal_unpin = true;
                return;
            }
            let screen = vctx.screen_rect();
            let card = screen;
            egui::CentralPanel::default()
                .frame(Frame::none().fill(Color32::from_rgb(0xF6, 0xEF, 0xDF)))
                .show(vctx, |ui| {
                    let p = ui.painter();
                    p.rect_filled(card, Rounding::same(10.0), Color32::from_rgb(0xF6, 0xEF, 0xDF));
                    p.rect_stroke(
                        card.shrink(0.5),
                        Rounding::same(10.0),
                        Stroke::new(1.0_f32, ui::rgba(0x74, 0x6C, 0x59, 0x80)),
                    );
                    let content = Rect::from_min_max(
                        pos2(card.left() + 11.0, card.top() + 8.0),
                        pos2(card.right() - 11.0, card.bottom() - 11.0),
                    );
                    p.circle_filled(pos2(content.left() + 2.5, content.top() + 6.0), 2.5, ui::VERMILION);
                    p.text(
                        pos2(content.left() + 10.0, content.top() + 2.0),
                        Align2::LEFT_TOP,
                        "一  樹",
                        ui::sans(8.0),
                        ui::MUTED,
                    );
                    for dx in [0.0f32, 4.0] {
                        for dy in [0.0f32, 4.0] {
                            p.circle_filled(
                                pos2(content.right() - 8.0 + dx, content.top() + 2.0 + dy),
                                1.2,
                                Color32::from_rgb(0xA9, 0xA0, 0x8F),
                            );
                        }
                    }

                    let active = self.is_active();
                    let progress = if active { self.progress } else { 0.0 };
                    let tree = self
                        .active_tree()
                        .cloned()
                        .unwrap_or_else(|| self.selected_tree().clone());
                    let footer_h = 66.0;
                    let img_area = Rect::from_min_max(
                        pos2(content.left(), content.top() + 14.0),
                        pos2(content.right(), content.bottom() - footer_h),
                    );
                    p.circle_filled(
                        pos2(img_area.center().x, img_area.center().y - 2.0),
                        61.0,
                        ui::rgba(0xD9, 0xE2, 0xCD, 0x66),
                    );
                    let scale_tree = if active {
                        (0.94 + 0.06 * progress) as f32
                    } else {
                        0.94
                    };
                    let image_path = tree.stage_image_path(progress);
                    if let Some((tex_id, tex_size)) = self.textures.get(vctx, &image_path) {
                        let fit = ui::fit_rect(tex_size, img_area.shrink2(vec2(8.0, 2.0)));
                        let scaled_size = fit.size() * scale_tree;
                        let bottom_center = pos2(fit.center().x, fit.bottom());
                        let scaled_rect = Rect::from_min_size(
                            pos2(bottom_center.x - scaled_size.x / 2.0, bottom_center.y - scaled_size.y),
                            scaled_size,
                        );
                        let mut mesh = egui::epaint::Mesh::default();
                        mesh.texture_id = tex_id;
                        mesh.vertices.push(egui::epaint::Vertex { pos: scaled_rect.left_top(), uv: pos2(0.0, 0.0), color: Color32::WHITE });
                        mesh.vertices.push(egui::epaint::Vertex { pos: scaled_rect.right_top(), uv: pos2(1.0, 0.0), color: Color32::WHITE });
                        mesh.vertices.push(egui::epaint::Vertex { pos: scaled_rect.left_bottom(), uv: pos2(0.0, 1.0), color: Color32::WHITE });
                        mesh.vertices.push(egui::epaint::Vertex { pos: scaled_rect.right_bottom(), uv: pos2(1.0, 1.0), color: Color32::WHITE });
                        mesh.add_triangle(0, 1, 2);
                        mesh.add_triangle(2, 1, 3);
                        p.add(egui::Shape::mesh(mesh));
                    }

                    let footer_top = content.bottom() - footer_h + 4.0;
                    let g_name = p.layout_no_wrap(tree.name_jp.clone(), ui::serif(15.0), ui::INK);
                    let g_tier = p.layout_no_wrap(tree.tier_label().to_string(), ui::sans(8.0), ui::MUTED);
                    let total_w = g_name.size().x + 6.0 + g_tier.size().x;
                    let start_x = content.center().x - total_w / 2.0;
                    p.galley(pos2(start_x, footer_top), g_name.clone(), ui::INK);
                    p.galley(
                        pos2(start_x + g_name.size().x + 6.0, footer_top + g_name.size().y - g_tier.size().y - 2.0),
                        g_tier,
                        ui::MUTED,
                    );
                    if active {
                        p.text(
                            pos2(content.center().x, footer_top + 22.0),
                            Align2::CENTER_TOP,
                            self.remaining_text(),
                            ui::serif(20.0),
                            ui::INK,
                        );
                    } else {
                        p.text(
                            pos2(content.center().x, footer_top + 24.0),
                            Align2::CENTER_TOP,
                            "静候一树",
                            ui::serif(13.0),
                            ui::MUTED,
                        );
                    }
                    let bar_rect = Rect::from_min_max(
                        pos2(content.left() + 4.0, content.bottom() - 5.0),
                        pos2(content.right() - 4.0, content.bottom() - 1.0),
                    );
                    p.rect_filled(bar_rect, Rounding::same(2.0), Color32::from_rgb(0xDE, 0xD5, 0xC4));
                    let f = if active { progress.clamp(0.0, 1.0) as f32 } else { 0.0 };
                    if f > 0.0 {
                        let w = (bar_rect.width() * f).max(4.0);
                        p.rect_filled(
                            Rect::from_min_size(bar_rect.min, vec2(w, bar_rect.height())),
                            Rounding::same(2.0),
                            ui::MOSS,
                        );
                    }

                    let resp = ui.interact(card, ui.id().with("desktop-card"), Sense::click_and_drag());
                    if resp.double_clicked() {
                        signal_open = true;
                    }
                    if resp.drag_started() {
                        vctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    resp.context_menu(|ui| {
                        if ui.button("打开京都专注轻机枪").clicked() {
                            signal_open = true;
                            ui.close_menu();
                        }
                        let mut top = self.state.settings.desktop_tree_topmost;
                        if ui.checkbox(&mut top, "保持在其他窗口上方").changed() {
                            signal_topmost = Some(top);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("取消桌面固定").clicked() {
                            signal_unpin = true;
                            ui.close_menu();
                        }
                    });
                });
            new_rect = vctx.input(|i| i.viewport().outer_rect);
        });

        if signal_open {
            self.show_main(ctx);
        }
        if signal_unpin {
            self.set_desktop_visible(false);
        }
        if let Some(top) = signal_topmost {
            self.set_desktop_topmost(top);
        }
        if let Some(rect) = new_rect {
            let pos = rect.min;
            let changed = match (
                self.state.settings.desktop_tree_left,
                self.state.settings.desktop_tree_top,
            ) {
                (Some(l), Some(t)) => {
                    (l - pos.x as f64).abs() > 0.5 || (t - pos.y as f64).abs() > 0.5
                }
                _ => true,
            };
            if changed && !ctx.input(|i| i.pointer.any_down()) {
                self.state.settings.desktop_tree_left = Some(pos.x as f64);
                self.state.settings.desktop_tree_top = Some(pos.y as f64);
                self.store.try_save(&mut self.state);
            }
        }
    }
}

impl KyotoApp {
    /// One complete UI frame. Separated from the `eframe::App` trait impl so
    /// the exact same rendering and event handling can be driven headlessly
    /// by the UI integration tests with `egui::Context::run`.
    pub fn ui_frame(&mut self, ctx: &Context) {
        self.poll_tray(ctx);

        if ctx.input(|i| i.viewport().close_requested()) && !self.exit_requested {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide_to_tray(ctx);
        }

        let now = Utc::now();
        let events = self
            .engine
            .tick(&mut self.state, &self.store, &mut self.platform, now);
        self.handle_events(ctx, events);

        self.titlebar_ui(ctx);
        self.sidebar_ui(ctx);

        let page = self.page;
        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(ui::PAPER)
                    .inner_margin(Margin {
                        left: 34.0,
                        right: 28.0,
                        top: 24.0,
                        bottom: 22.0,
                    }),
            )
            .show(ctx, |ui| match page {
                Page::Home => self.home_ui(ui),
                Page::Guide => self.guide_ui(ui),
                Page::Forest => self.forest_ui(ui),
                Page::Settings => self.settings_ui(ui),
            });

        self.modal_ui(ctx);
        self.desktop_viewport(ctx);
        self.sync_tray();

        // Keep countdown, sway animation, tray polling and heartbeat ticking
        // alive even when nothing is being clicked.
        ctx.request_repaint_after(Duration::from_millis(150));
    }
}

impl App for KyotoApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.ui_frame(ctx);
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ActiveSession;
    use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    use std::path::PathBuf;

    struct Harness {
        ctx: egui::Context,
        app: KyotoApp,
        time: f64,
        dir: PathBuf,
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Harness {
        fn new(name: &str, state: Option<AppState>) -> Self {
            eprintln!("[dbg] harness new start {name}");
            let ctx = egui::Context::default();
            eprintln!("[dbg] harness ctx ok");
            configure_fonts_and_style(&ctx);
            eprintln!("[dbg] harness fonts ok");
            eprintln!("[dbg] h: before temp_dir");
            let base = std::env::temp_dir();
            eprintln!("[dbg] h: temp_dir={:?}", base);
            let id = uuid::Uuid::new_v4();
            eprintln!("[dbg] h: uuid={id}");
            let dir = base.join(format!("kyoto-ui-test-{name}-{id}"));
            eprintln!("[dbg] h: before create_dir_all {:?}", dir);
            std::fs::create_dir_all(&dir).unwrap();
            eprintln!("[dbg] h: after create_dir_all");
            let store = StateStore::at(dir.clone(), None);
            eprintln!("[dbg] h: after StateStore::at");
            if let Some(mut st) = state {
                eprintln!("[dbg] h: before st.normalize");
                st.normalize();
                eprintln!("[dbg] h: after st.normalize; before store.save");
                store.save(&mut st).unwrap();
                eprintln!("[dbg] h: after store.save");
            }
            eprintln!("[dbg] harness store ok");
            let app = KyotoApp::with_store(store);
            eprintln!("[dbg] harness app ok");
            let mut harness = Self {
                ctx,
                app,
                time: 1.0,
                dir,
            };
            harness.frame(vec![]);
            eprintln!("[dbg] harness first frame ok");
            harness
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.05;
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 760.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            eprintln!("[dbg] frame start t={}", self.time);
            let app = &mut self.app;
            let _ = self.ctx.run(raw, |ctx| app.ui_frame(ctx));
            eprintln!("[dbg] frame end t={}", self.time);
        }

        fn click(&mut self, pos: Pos2) {
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::default(),
            }]);
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::default(),
            }]);
            self.frame(vec![]);
        }

        fn type_text(&mut self, text: &str) {
            self.frame(vec![Event::Text(text.to_string())]);
            self.frame(vec![]);
        }
    }

    fn active_state(started_seconds_ago: i64, target_minutes: i32) -> AppState {
        let now = Utc::now();
        let mut state = AppState::default();
        state.active_session = Some(ActiveSession {
            id: uuid::Uuid::new_v4(),
            tree_id: "ume".to_string(),
            goal_title: "读完这一章".to_string(),
            target_minutes,
            started_utc: now - chrono::Duration::seconds(started_seconds_ago),
            last_heartbeat_utc: now,
        });
        state
    }

    #[test]
    fn start_button_starts_a_focus_session() {
        let mut h = Harness::new("start", None);
        h.click(pos2(962.0, 523.0));
        let session = h
            .app
            .state
            .active_session
            .as_ref()
            .expect("clicking the primary button should start a session");
        assert_eq!(session.tree_id, "somei_yoshino");
        assert_eq!(session.target_minutes, 25);
        assert_eq!(session.goal_title, "一段安静的时间");
        // The session is persisted immediately.
        assert!(h.app.store.load().active_session.is_some());
    }

    #[test]
    fn sidebar_navigation_and_tree_detail_modal() {
        let mut h = Harness::new("nav", None);
        h.click(pos2(118.0, 338.0));
        assert_eq!(h.app.page, Page::Guide);
        h.click(pos2(372.0, 300.0));
        assert!(matches!(
            h.app.modal,
            Some(Modal::TreeDetail { tree_idx: 0 })
        ));
        // Escape closes the detail modal.
        h.frame(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }]);
        h.frame(vec![]);
        assert!(h.app.modal.is_none());
    }

    #[test]
    fn tree_picker_selects_a_different_tree() {
        let mut h = Harness::new("picker", None);
        h.click(pos2(962.0, 263.0));
        assert!(matches!(h.app.modal, Some(Modal::TreePicker(_))));
        // Second card in the picker grid: 山桜 / yamazakura.
        h.click(pos2(321.0, 262.0));
        h.click(pos2(853.0, 524.0));
        assert_eq!(h.app.state.settings.selected_tree_id, "yamazakura");
        assert!(h.app.modal.is_none());
        assert_eq!(h.app.page, Page::Home);
    }

    #[test]
    fn settings_page_adds_a_normalized_blacklist_entry() {
        let mut h = Harness::new("settings", None);
        h.click(pos2(118.0, 470.0));
        assert_eq!(h.app.page, Page::Settings);
        h.click(pos2(580.0, 264.0));
        h.type_text("steam");
        h.click(pos2(908.0, 264.0));
        assert_eq!(
            h.app.state.settings.blacklist,
            vec!["steam.exe".to_string()]
        );
        assert!(h.app.blacklist_error.is_empty());
        assert_eq!(
            h.app.store.load().settings.blacklist,
            vec!["steam.exe".to_string()]
        );
    }

    #[test]
    fn completing_a_session_shows_the_outcome_modal() {
        let state = active_state(61, 1);
        let mut h = Harness::new("complete", Some(state));
        // Let the engine's ~900 ms throttle open so the next frame processes.
        std::thread::sleep(Duration::from_millis(1000));
        h.frame(vec![]);
        assert!(h.app.state.active_session.is_none());
        assert_eq!(h.app.state.records.len(), 1);
        assert_eq!(h.app.state.records[0].outcome, SessionOutcome::Completed);
        assert!(h.app.state.records[0].elapsed_seconds >= 60);
        assert!(matches!(
            h.app.modal,
            Some(Modal::Outcome(FocusRecord {
                outcome: SessionOutcome::Completed,
                ..
            }))
        ));
        // Persisted as finished, with the record present.
        let stored = h.app.store.load();
        assert!(stored.active_session.is_none());
        assert_eq!(stored.records.len(), 1);
    }

    #[test]
    fn abandon_button_opens_confirmation_and_records_abandoned() {
        let state = active_state(10, 25);
        eprintln!("[dbg] abandon: state built");
        let mut h = Harness::new("abandon", Some(state));
        eprintln!("[dbg] abandon: harness built");
        h.click(pos2(1105.0, 421.0));
        eprintln!("[dbg] abandon: click1 done");
        assert!(matches!(h.app.modal, Some(Modal::ConfirmAbandon)));
        assert!(h.app.state.active_session.is_some());
        h.click(pos2(747.0, 386.0));
        eprintln!("[dbg] abandon: click2 done");
        assert!(h.app.state.active_session.is_none());
        assert_eq!(h.app.state.records.len(), 1);
        assert_eq!(h.app.state.records[0].outcome, SessionOutcome::Abandoned);
        assert_eq!(h.app.state.records[0].reason, "主动结束了本次专注。");
        assert!(matches!(
            h.app.modal,
            Some(Modal::Outcome(FocusRecord {
                outcome: SessionOutcome::Abandoned,
                ..
            }))
        ));
    }

    #[test]
    fn stale_session_is_interrupted_on_resume_and_outcome_is_shown() {
        let mut state = active_state(300, 25);
        state
            .active_session
            .as_mut()
            .unwrap()
            .last_heartbeat_utc = Utc::now() - chrono::Duration::seconds(100);
        let mut h = Harness::new("resume-stale", Some(state));
        let now = Utc::now();
        let events = h
            .app
            .engine
            .resume_if_possible(&mut h.app.state, &h.app.store, now);
        h.app.handle_events(&h.ctx, events);
        h.frame(vec![]);
        assert!(h.app.state.active_session.is_none());
        assert_eq!(h.app.state.records.len(), 1);
        assert_eq!(
            h.app.state.records[0].outcome,
            SessionOutcome::Interrupted
        );
        assert!(h.app.state.records[0].reason.contains("90 秒"));
        assert!(matches!(
            h.app.modal,
            Some(Modal::Outcome(FocusRecord {
                outcome: SessionOutcome::Interrupted,
                ..
            }))
        ));
    }

    #[test]
    fn blacklist_add_validation_rules() {
        let mut h = Harness::new("blacklist-rules", None);
        assert!(h.app.add_blacklist("   ").is_err());
        let own = platform::current_process_name();
        let own_stem = own.strip_suffix(".exe").unwrap_or(&own).to_string();
        let own_error = h.app.add_blacklist(&own_stem).unwrap_err();
        assert!(own_error.contains("不用把京都专注轻机枪自己加进来"));
        assert!(h.app.add_blacklist("chrome").is_ok());
        assert_eq!(h.app.state.settings.blacklist, vec!["chrome.exe".to_string()]);
        assert!(h.app.add_blacklist("CHROME.EXE").is_err());
        assert_eq!(h.app.state.settings.blacklist.len(), 1);
    }
}
