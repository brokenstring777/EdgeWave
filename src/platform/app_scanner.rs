mod desktop;
mod scan;
mod sources;

pub use desktop::{
    clean_launch_display_name, collect_desktop_dirs, localized_display_name,
    resolve_known_folder_placeholder, user_desktop_dir,
};
pub(in crate::platform::app_scanner) use desktop::classify_path;
pub use scan::scan_apps_in_current_sta_cancellable;
pub(super) use sources::resolve_shortcut_target;
use desktop::resolve_folders_with_known_paths;
use crate::core::app_dedup::AppSource;
use crate::core::model::{AppKind, CustomLaunchOptions};

pub(super) struct RawItem {
    pub(super) source: AppSource,
    pub(super) name: String,
    pub(super) target: String,
    pub(super) kind: AppKind,
    pub(super) is_custom: bool,
    pub(super) custom_launch: Option<CustomLaunchOptions>,
}
