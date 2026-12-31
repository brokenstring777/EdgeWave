mod context_menu;
mod drag_reorder;
mod folders;
mod group_picker;
mod keyboard;
mod micro_ui;
mod motion;
mod music;
mod pointer;
mod popover_filter;
mod popover_nav;
mod power_mode;
mod search_state;
mod shortcut_help;
mod state_lifecycle;
mod view_layout;

pub use self::search_state::SearchSlotTarget;

use crate::core::config::AppConfig;
use crate::core::context_menu::{ContextMenuAction, ContextMenuState, ContextMenuTarget};
use crate::core::drag_reorder::{DragSession, ReorderCommand};
use crate::core::i18n::UiLang;
use crate::core::layout::{HitTarget, LayoutFrame, OnboardingLayout, PanelSide};
use crate::core::micro_ui::{ListScrollCueState, RailBubbleState};
use crate::core::model::{AppEntry, FolderItem, FolderSpec, LauncherSnapshot};
use crate::core::music::{MusicCommand, MusicCoverImage, MusicStripState};
use crate::core::popover_nav::PopoverNavStack;
use crate::core::power_mode::{RuntimePowerTier, SystemPowerSnapshot};
use crate::core::qyin_glass::{GlassMotion, GlassStyle};
use crate::core::recent_launches::RecentLaunches;
use crate::core::search_highlight::Utf16HighlightRange;
use crate::core::shortcut_help::ShortcutHelpLayout;
use crate::core::smooth_motion::{PopoverAnim, SmoothScroll};
use crate::core::text_edit::SingleLineEditor;
use crate::core::toast::ToastState;
use crate::core::wave_physics::{EntranceAnim, WavePhysics};
use crate::core::window_switch::WindowCycleState;
use std::collections::{HashMap, HashSet};

pub const SEARCH_MAX_CHARS: usize = 48;
pub const RENAME_MAX_CHARS: usize = 32;
pub const ALIAS_EDITOR_MAX_CHARS: usize = crate::core::config::MAX_ALIAS_INPUT_CHARS;
pub const CUSTOM_ARGS_MAX_CHARS: usize = 256;
pub const CUSTOM_LINK_MAX_CHARS: usize = 2300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopBarMode {
    Hidden,
    Search,
    RecordingHotkey {
        status_msg: Option<String>,
        is_error: bool,
    },
    RenameFolder {
        folder_id: String,
        editor: SingleLineEditor,
    },
    CreateAppGroup {
        initial_app: Option<String>,
        editor: SingleLineEditor,
    },
    EditAppAliases {
        app_name: String,
        editor: SingleLineEditor,
    },
    EditCustomArgs {
        custom_index: usize,
        app_name: String,
        editor: SingleLineEditor,
    },
    EditCustomLink {
        edit_index: Option<usize>,
        editor: SingleLineEditor,
    },
    EditAppGroup {
        group_id: String,
        group_name: String,
        initial_count: usize,
    },
}

#[derive(Debug)]
pub enum ClickOutcome {
    None,
    LaunchAndHide(String),
    LaunchApp {
        app_id: String,
        target: String,
    },
    OpenFolder(String),
    DrillIntoPopoverDir {
        name: String,
        path: String,
    },
    PopoverNavigateBack,
    TogglePopoverSort,
    TogglePopoverFilter,
    FocusPopoverFilter(f32),
    ClearOrClosePopoverFilter,
    LaunchAppGroup(String),
    ManageAppGroup(String),
    ToggleGroupMember(String),
    EnterSearch,
    TogglePinPanel,
    FocusTopBar(f32),
    TopBarAction,
    SwitchToAppsMode,
    ExpandFromAmbient,
    DismissOnboarding,
    ContextMenuExecuted {
        target: ContextMenuTarget,
        action: ContextMenuAction,
        app_id: Option<String>,
    },
    ContextMenuDismissed,
    ReorderCommitted(ReorderCommand),
    MusicCommand(MusicCommand),
    NeedFrame,
}

impl ClickOutcome {
    /// 提取启动目标路径与可选精确 `app_id`（非启动类 outcome 返回 `None`）。
    pub fn into_launch_parts(self) -> Option<(String, Option<String>)> {
        match self {
            Self::LaunchAndHide(target) => Some((target, None)),
            Self::LaunchApp { app_id, target } => Some((target, Some(app_id))),
            _ => None,
        }
    }
}

/// 主 UI 状态协调器：连接纯逻辑 `core/` 与 `render/`、`platform/`。
pub struct AppState {
    pub config: AppConfig,
    pub system_lang: UiLang,
    pub ui_lang: UiLang,
    pub snapshot: LauncherSnapshot,
    pub running_exe_keys: HashSet<String>,
    pub window_cycle: WindowCycleState,
    home_apps: Vec<AppEntry>,
    all_apps_cache: Vec<AppEntry>,
    pub top_bar: TopBarMode,
    pub search_entered_from_peek: bool,
    pub search_editor: SingleLineEditor,
    pub search_selected: usize,
    search_results: Vec<AppEntry>,
    pub search_folder_results: Vec<FolderSpec>,
    pub search_highlights: HashMap<String, Vec<Utf16HighlightRange>>,
    pub recent_launches: RecentLaunches,
    pub wave: WavePhysics,
    pub entrance: EntranceAnim,
    pub side: PanelSide,
    pub is_expanded: bool,
    pub is_ambient: bool,
    /// 临时钉住面板（防自动收起与外部点击），纯运行态绝不持久化至 config.toml。
    pub panel_pinned: bool,
    pub ambient_time: String,
    pub ambient_date: String,
    pub active_slot: usize,
    pub hover: HitTarget,
    pub cursor_dip: Option<(f32, f32)>,
    pub scroll_offset: f32,
    pub scanning: bool,
    pub width_dip: f32,
    pub height_dip: f32,
    pub work_inset_top_dip: f32,
    pub work_inset_bottom_dip: f32,
    pub open_folder_id: Option<String>,
    pub popover_nav: PopoverNavStack,
    popover_request_id: u64,
    popover_pending_restore_scroll: Option<f32>,
    pub popover_items: Vec<FolderItem>,
    pub popover_error: Option<crate::core::folder_reader::FolderReadError>,
    pub popover_loading: bool,
    pub popover_scroll_offset: f32,
    pub popover_filter_active: bool,
    pub popover_filter_editor: SingleLineEditor,
    pub popover_filtered_indices: Vec<usize>,
    pub popover_filter_highlights: HashMap<usize, Vec<Utf16HighlightRange>>,
    pub pending_hover_folder: Option<String>,
    suppressed_hover_folder: Option<String>,
    pub context_menu: Option<ContextMenuState>,
    pub toast: Option<ToastState>,
    toast_entered_hold: bool,
    pub onboarding_active: bool,
    pub onboarding_layout: Option<OnboardingLayout>,
    pub onboarding_btn_hovered: bool,
    pub shortcut_help_layout: Option<ShortcutHelpLayout>,
    pub layout: LayoutFrame,
    pub music: MusicStripState,
    pub music_cover: Option<MusicCoverImage>,
    pub glass_style: GlassStyle,
    pub system_reduce_motion: bool,
    /// 运行态电源快照（插电 / 电池 / 节能模式），仅运行态生效，绝不写回 `config.toml`。
    pub power_snapshot: SystemPowerSnapshot,
    /// 运行态省电档位；与用户保存的玻璃档位（`config.resolved_glass_density()`）严格分离。
    pub power_tier: RuntimePowerTier,
    pub rail_tab_motion: GlassMotion,
    pub row_motions: HashMap<String, GlassMotion>,
    pub popover_launch_btn_motion: GlassMotion,
    pub popover_btn_motion: GlassMotion,
    pub popover_row_motions: HashMap<usize, GlassMotion>,
    pub pressed_target: Option<HitTarget>,
    press_origin_dip: Option<(f32, f32)>,
    press_dragged_out: bool,
    pub drag: DragSession,
    suppress_next_left_click: bool,
    pub keyboard_focus: Option<HitTarget>,
    pub rail_bubble: RailBubbleState,
    pub list_scroll_cue: ListScrollCueState,
    rail_bubble_render_pending: bool,
    list_scroll_cue_arm_requested: bool,
    list_scroll_cue_cancel_requested: bool,
    pub list_scroll: SmoothScroll,
    pub popover_scroll: SmoothScroll,
    pub popover_anim: PopoverAnim,
    popover_geometry_sync_requested: bool,
    motion_render_pending: bool,
}
