//! System tray icon and context menu (via `tray-icon` / `muda`).

use tray_icon::menu::{
    CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem,
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayAction {
    OpenMain,
    ToggleDesktop,
    Exit,
}

pub struct Tray {
    _icon: TrayIcon,
    open_item: MenuItem,
    desktop_item: CheckMenuItem,
    exit_item: MenuItem,
}

impl Tray {
    pub fn new(rgba: Vec<u8>, width: u32, height: u32) -> Option<Self> {
        let open_item = MenuItem::with_id("kyoto-open", "打开京都专注轻机枪", true, None);
        let desktop_item = CheckMenuItem::with_id(
            "kyoto-desktop",
            "显示桌面小树",
            true,
            false,
            None,
        );
        let separator = PredefinedMenuItem::separator();
        let exit_item = MenuItem::with_id("kyoto-exit", "退出", true, None);

        let menu = Menu::new();
        menu.append_items(&[&open_item, &desktop_item, &separator, &exit_item])
            .ok()?;
        let icon = Icon::from_rgba(rgba, width, height).ok()?;
        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("京都专注轻机枪 · 静候一树")
            .with_icon(icon)
            // Windows: right click opens the menu, left double-click opens the
            // main window (the tray-icon default of menu-on-left-click would
            // swallow the second click of a double-click).
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        Some(Self {
            _icon: tray_icon,
            open_item,
            desktop_item,
            exit_item,
        })
    }

    pub fn set_tooltip(&self, text: &str) {
        let _ = self._icon.set_tooltip(Some(text));
    }

    pub fn set_desktop_checked(&self, checked: bool) {
        self.desktop_item.set_checked(checked);
    }

    pub fn hide(&self) {
        let _ = self._icon.set_visible(false);
    }

    /// Drain pending menu / tray icon events.
    pub fn poll(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == *self.open_item.id() {
                actions.push(TrayAction::OpenMain);
            } else if event.id == *self.desktop_item.id() {
                actions.push(TrayAction::ToggleDesktop);
            } else if event.id == *self.exit_item.id() {
                actions.push(TrayAction::Exit);
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
            {
                actions.push(TrayAction::OpenMain);
            }
            // A single left click is reserved for opening the context menu.
            let _ = MouseButtonState::Up;
        }
        actions
    }
}
