pub mod app_scanner;
pub mod autostart;
pub mod backup_dialogs;
pub mod desktop_watcher;
pub mod edge_watcher;
pub mod fullscreen;
pub mod icon_cache;
pub mod ime;
mod lang;
pub mod launcher;
pub mod monitor;
pub mod power;
pub mod shell_menu;
pub mod tray;
mod tray_zone;
pub mod wallpaper;
pub mod worker;

pub use self::lang::{detect_system_ui_lang, detect_system_uses_12_hour_time};
