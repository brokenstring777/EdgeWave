//! EdgeWave 原生 3 页极简纯色设置面板核心模块（纯 Rust，零 `unsafe`，零 `windows::`）。
//!
//! ## UI/UX 视觉与交互设计规范摘要（v1.4.0 F1 定稿）
//!
//! - **视觉定位**：参照 Windows 11 原生设置页的清爽分层纯色卡片，深/浅两套高对比度不透明 Token
//!   （`a = 1.0`，见 [`theme::SettingsTheme`]）；**严禁背景抓屏、液态玻璃折射展厅、复杂折射滑块与主题编辑器**。
//! - **关键色板 Token**：
//!   - 浅色：窗口 `#F3F3F3` / 侧栏 `#EBEBEB` / 卡片 `#FFFFFF`（描边 `#E0E0E5`） / 底栏 `#F7F7F9`
//!     / 主字 `#18181B` / 次字 `#52525B` / 强调 `#0F5CBD`（配 `#FFFFFF` 字） / 危险 `#B91C1C` / 焦点环 `#0F5CBD`。
//!   - 深色：窗口 `#202020` / 侧栏 `#191919` / 卡片 `#2B2B2E`（描边 `#3F3F45`） / 底栏 `#1B1B1E`
//!     / 主字 `#F4F4F6` / 次字 `#B8B8C2` / 强调 `#60A5FA`（配 `#0B1220` 深字） / 危险 `#F87171` / 焦点环 `#93C5FD`。
//! - **字体层级（DIP，DirectWrite 映射）**：页标题 `22.0` / 分组标题 `14.0` / 控件标题 `13.5`
//!   / 导航 `13.5` / 按钮 `13.0` / 底栏状态 `12.5` / 说明与角标 `12.0`。
//! - **窗口与间距规格**：默认逻辑尺寸 `760×580 DIP`（最小 `640×460 DIP`）；
//!   左侧导航栏宽度 `188 DIP`（宽屏 `>=720`）/ `172 DIP`（紧凑）；底部固定操作栏 `60 DIP`；
//!   卡片圆角 `8 DIP`、控件圆角 `6 DIP`、焦点环 `2 DIP`；内容区严格裁剪，滚轮步进 `48 DIP`。
//! - **固定 3 页结构**：
//!   1. `呼出与屏蔽 / Trigger & Quiet`：侧边、多屏、悬停速度、触发区预设（自定义区间只读保留）、松手缓冲步进、热键开关与录制、全屏隐藏、免打扰黑名单。
//!   2. `内容与习惯 / Content & Shortcuts`：应用来源预设、商店应用开关、自定义快捷方式、搜索别名一览、自选图标一览、失效路径体检入口。
//!   3. `外观与备份 / Appearance & Backup`：明暗模式、三档玻璃效果（无折射滑块）、高光强弱、图标风格、字母气泡、高亮随壁纸、空桌面欣赏与时钟、动态刷新四选一、自动省电、开机自启（只读系统态）、语言、导出/导入/恢复备份。
//! - **四态隔离与底部固定栏**：所有修改仅写入 `draft`；`预览效果` 仅在外观视觉项相对基线变化（或预览已过期）时启用并显式发 `PreviewConfig`；
//!   `取消` / 关窗丢弃草稿并在预览态发 `RevertPreview(baseline)`；`保存并应用` 发 `CommitConfig`，宿主落盘成功后调 `mark_committed()`。
//! - **键盘与无障碍**：完整 `Tab` / `Shift+Tab` / `↑` / `↓` 环绕焦点，移动焦点时自动滚入可视区防底栏遮挡；`Space`/`Enter` 激活，`Esc` 取消并撤销预览。

// F1 阶段仅交付纯逻辑地基与单测；F2/F3 接入 Win32/D2D 渲染窗口后移除此属性。
#![allow(dead_code)]

mod activate;
mod compare;
mod geometry;
pub mod layout;
mod pages;
pub mod state;
pub mod texts;
pub mod theme;

#[cfg(test)]
mod tests;

// F1 阶段仅落地纯逻辑与单测，F2/F3 渲染与宿主层接入前保留完整公共导出面。
#[allow(unused_imports)]
pub use self::geometry::rect_intersect;
pub(crate) use self::pages::{
    estimate_lines, ROW_DESC_LINE_H_DIP, ROW_LABEL_LINE_H_DIP, ROW_TEXT_GAP_DIP,
    ROW_TEXT_PAD_Y_DIP,
};
#[allow(unused_imports)]
pub use self::layout::{
    build_layout, handle_key, ButtonTone, FooterButtonLayout, HitRegion, InlineAction,
    NavItemLayout, SegmentOption, SettingsControlKind, SettingsHit, SettingsKey,
    SettingsLayoutFrame, SettingsRow, SettingsSection,
};
#[allow(unused_imports)]
pub use self::state::{
    can_step_release_guard_down, can_step_release_guard_up, config_eq, step_release_guard_down,
    step_release_guard_up, visual_config_diff, FooterStatus, SettingsAction, SettingsEffect,
    SettingsExternalState, SettingsHitId, SettingsPage, SettingsSession, ThemeChoice,
    RELEASE_GUARD_STEPS,
};
#[allow(unused_imports)]
pub use self::texts::{
    custom_hover_delay_note, custom_live_interval_note, custom_source_note,
    custom_trigger_zone_note, format_ms_value, hotkey_status_note, missing_paths_badge,
    settings_texts, SettingsTexts,
};
#[allow(unused_imports)]
pub use self::theme::{
    RgbaColor, SettingsTheme, SettingsTypography, CARD_RADIUS_DIP, CONTROL_RADIUS_DIP,
    DEFAULT_WINDOW_H_DIP, DEFAULT_WINDOW_W_DIP, FOCUS_RING_STROKE_DIP, FOOTER_H_DIP,
    MIN_WINDOW_H_DIP, MIN_WINDOW_W_DIP, SCROLL_BAR_MARGIN_DIP, SCROLL_BAR_W_DIP, SCROLL_STEP_DIP,
    SETTINGS_TYPOGRAPHY, SIDEBAR_BREAKPOINT_W_DIP, SIDEBAR_W_COMPACT_DIP, SIDEBAR_W_WIDE_DIP,
};
