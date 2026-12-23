use super::expand_env_vars;
use super::schema::{
    normalize_release_guard_ms, AppConfig, CustomAppConfig, SensitivityPreset, SourcePreset,
    TriggerZonePreset,
};
use crate::core::i18n::LanguagePref;
use crate::core::icon_normalize::IconStyle;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};
use crate::core::search::HotkeySpec;
use std::path::Path;

pub const DEFAULT_LIVE_BACKDROP_INTERVAL_MS: u64 = 850;
pub const MIN_LIVE_BACKDROP_INTERVAL_MS: u64 = 250;
pub const MAX_LIVE_BACKDROP_INTERVAL_MS: u64 = 5000;

/// 动态壁纸实时跟随节拍预设（仅在显式开启 `live_backdrop_refresh` 且非 `minimal` 档位下生效）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveBackdropIntervalPreset {
    Fast,
    Standard,
    Eco,
}

impl LiveBackdropIntervalPreset {
    pub fn from_ms(ms: u64) -> Option<Self> {
        match ms {
            500 => Some(Self::Fast),
            850 => Some(Self::Standard),
            1500 => Some(Self::Eco),
            _ => None,
        }
    }

    pub fn interval_ms(self) -> u64 {
        match self {
            Self::Fast => 500,
            Self::Standard => DEFAULT_LIVE_BACKDROP_INTERVAL_MS,
            Self::Eco => 1500,
        }
    }
}

pub fn normalize_live_backdrop_interval_ms(ms: u64) -> u64 {
    if ms == 0 {
        DEFAULT_LIVE_BACKDROP_INTERVAL_MS
    } else {
        ms.clamp(MIN_LIVE_BACKDROP_INTERVAL_MS, MAX_LIVE_BACKDROP_INTERVAL_MS)
    }
}

impl AppConfig {
    pub fn is_hotkey_enabled(&self) -> bool {
        // 隐私默认关闭：只有显式写入 true 且键位可解析时才启用；缺字段/None 不注册全局热键。
        self.edge.hotkey_enabled == Some(true) && HotkeySpec::parse(&self.edge.hotkey).is_some()
    }

    pub fn effective_hotkey(&self) -> Option<HotkeySpec> {
        if self.is_hotkey_enabled() {
            HotkeySpec::parse(&self.edge.hotkey)
        } else {
            None
        }
    }

    pub fn resolved_language_pref(&self) -> LanguagePref {
        LanguagePref::parse(&self.appearance.language)
    }

    pub fn set_language(&mut self, pref: LanguagePref) {
        self.appearance.language = pref.as_config_str().to_string();
    }

    pub fn hotkey_display_label(&self) -> String {
        HotkeySpec::parse(&self.edge.hotkey)
            .map(|h| h.display_label())
            .unwrap_or_else(|| "Alt+Z".to_string())
    }

    pub fn toggle_hotkey_enabled(&mut self) -> bool {
        if self.is_hotkey_enabled() {
            self.edge.hotkey_enabled = Some(false);
            false
        } else {
            if HotkeySpec::parse(&self.edge.hotkey).is_none() {
                self.edge.hotkey = "Alt+Z".to_string();
            }
            self.edge.hotkey_enabled = Some(true);
            true
        }
    }

    pub fn set_hotkey(&mut self, spec: &HotkeySpec) {
        self.edge.hotkey = spec.display_label();
        self.edge.hotkey_enabled = Some(true);
    }

    pub fn toggle_desktop_ambient(&mut self) -> bool {
        self.appearance.desktop_ambient = !self.appearance.desktop_ambient;
        self.appearance.desktop_ambient
    }

    pub fn toggle_wallpaper_accent(&mut self) -> bool {
        self.appearance.follow_wallpaper_accent = !self.appearance.follow_wallpaper_accent;
        self.appearance.follow_wallpaper_accent
    }

    /// 4 选 1 动态壁纸玻璃刷新：`None` 关闭并保留原间隔，`Some(preset)` 开启并同步间隔；返回是否有变更。
    pub fn set_live_backdrop_mode(&mut self, mode: Option<LiveBackdropIntervalPreset>) -> bool {
        match mode {
            None => std::mem::replace(&mut self.appearance.live_backdrop_refresh, false),
            Some(preset) => {
                let ms = preset.interval_ms();
                let changed = !self.appearance.live_backdrop_refresh
                    || self.resolved_live_backdrop_interval_ms() != ms;
                self.appearance.live_backdrop_refresh = true;
                self.set_live_backdrop_interval_ms(ms);
                changed
            }
        }
    }

    pub fn toggle_rail_scrub_bubble(&mut self) -> bool {
        self.appearance.rail_scrub_bubble = !self.appearance.rail_scrub_bubble;
        self.appearance.rail_scrub_bubble
    }

    pub fn resolved_live_backdrop_interval_ms(&self) -> u64 {
        normalize_live_backdrop_interval_ms(self.appearance.live_backdrop_interval_ms)
    }

    pub fn live_backdrop_interval_preset(&self) -> Option<LiveBackdropIntervalPreset> {
        LiveBackdropIntervalPreset::from_ms(self.resolved_live_backdrop_interval_ms())
    }

    pub fn set_live_backdrop_interval_ms(&mut self, ms: u64) {
        self.appearance.live_backdrop_interval_ms = normalize_live_backdrop_interval_ms(ms);
    }

    pub fn set_theme(&mut self, theme: &str) {
        let normalized = match theme.trim().to_ascii_lowercase().as_str() {
            "light" => "light",
            "dark" => "dark",
            _ => "auto",
        };
        self.appearance.theme = normalized.to_string();
    }

    pub fn toggle_ignore_fullscreen(&mut self) -> bool {
        self.edge.ignore_fullscreen = !self.edge.ignore_fullscreen;
        self.edge.ignore_fullscreen
    }

    pub fn set_primary_monitor_only(&mut self, primary_only: bool) {
        self.edge.primary_monitor_only = primary_only;
    }
    pub fn sensitivity_preset(&self) -> Option<SensitivityPreset> {
        SensitivityPreset::from_hover_delay_ms(self.edge.hover_delay_ms)
    }
    pub fn set_sensitivity_preset(&mut self, preset: SensitivityPreset) {
        self.edge.hover_delay_ms = preset.hover_delay_ms();
    }
    pub fn trigger_zone_preset(&self) -> Option<TriggerZonePreset> {
        TriggerZonePreset::from_vertical_range(self.edge.vertical_range)
    }
    pub fn set_trigger_zone_preset(&mut self, preset: TriggerZonePreset) {
        self.edge.vertical_range = preset.vertical_range();
    }
    pub fn resolved_release_guard_ms(&self) -> u64 {
        normalize_release_guard_ms(self.edge.release_guard_ms)
    }
    pub fn is_in_fullscreen_blacklist(&self, exe_name: &str) -> bool {
        let needle = exe_name.trim();
        !needle.is_empty() && self.edge.fullscreen_blacklist.iter().any(|e| e.trim().eq_ignore_ascii_case(needle))
    }
    pub fn add_fullscreen_blacklist(&mut self, exe_name: &str) -> bool {
        let trimmed = exe_name.trim();
        if trimmed.is_empty() || self.is_in_fullscreen_blacklist(trimmed) { return false; }
        self.edge.fullscreen_blacklist.push(trimmed.to_string());
        true
    }
    pub fn remove_fullscreen_blacklist(&mut self, exe_name: &str) -> bool {
        let needle = exe_name.trim();
        if needle.is_empty() { return false; }
        let before = self.edge.fullscreen_blacklist.len();
        self.edge.fullscreen_blacklist.retain(|e| !e.trim().eq_ignore_ascii_case(needle));
        self.edge.fullscreen_blacklist.len() != before
    }
    pub fn remove_fullscreen_blacklist_at(&mut self, idx: usize) -> Option<String> {
        (idx < self.edge.fullscreen_blacklist.len())
            .then(|| self.edge.fullscreen_blacklist.remove(idx))
    }
    pub fn clear_fullscreen_blacklist(&mut self) -> usize {
        let n = self.edge.fullscreen_blacklist.len();
        self.edge.fullscreen_blacklist.clear();
        n
    }

    pub fn resolved_glass_density(&self) -> GlassDensity {
        GlassDensity::from_config(&self.appearance.glass_density)
    }

    pub fn set_glass_density(&mut self, density: GlassDensity) {
        self.appearance.glass_density = density.as_config_str().to_string();
    }

    pub fn resolved_glass_reflection(&self) -> GlassReflection {
        GlassReflection::from_config(&self.appearance.glass_reflection)
    }

    pub fn set_glass_reflection(&mut self, reflection: GlassReflection) {
        self.appearance.glass_reflection = reflection.as_config_str().to_string();
    }

    pub fn resolved_icon_style(&self) -> IconStyle {
        IconStyle::from_config(&self.appearance.icon_style, self.appearance.normalize_icons)
    }

    pub fn toggle_liquid_glass_icons(&mut self) -> bool {
        if self.resolved_icon_style() == IconStyle::LiquidGlass {
            self.appearance.normalize_icons = true;
            self.appearance.icon_style = "squircle".to_string();
            false
        } else {
            self.appearance.normalize_icons = true;
            self.appearance.icon_style = "liquid_glass".to_string();
            true
        }
    }

    pub fn source_preset(&self) -> Option<SourcePreset> {
        let src = self.filters.source.trim().to_ascii_lowercase();
        match src.as_str() {
            "" | "desktop" => Some(SourcePreset::Desktop),
            "apps" | "all" => Some(SourcePreset::Apps),
            _ => None,
        }
    }

    pub fn set_source_preset(&mut self, preset: SourcePreset) {
        match preset {
            SourcePreset::Desktop => {
                self.filters.source = "desktop".to_string();
            }
            SourcePreset::Apps => {
                self.filters.source = "apps".to_string();
                self.filters.include_uwp = true;
            }
        }
    }

    pub fn should_scan_desktop(&self) -> bool {
        let src = self.filters.source.trim().to_ascii_lowercase();
        matches!(
            src.as_str(),
            "" | "desktop" | "desktop+uwp" | "desktop_uwp" | "both" | "apps" | "all"
        )
    }

    pub fn should_scan_start_menu(&self) -> bool {
        let src = self.filters.source.trim().to_ascii_lowercase();
        matches!(src.as_str(), "start_menu" | "both" | "apps" | "all")
    }

    /// 当 `source = "desktop"` 时保持桌面纯净不混入商店应用；
    /// 当 `source` 为 `"apps"` / `"all"` / `"desktop+uwp"` / `"desktop_uwp"` / `"start_menu"` / `"both"` 且 `include_uwp = true`，或 `source = "uwp"` 时扫描 UWP。
    pub fn should_scan_uwp(&self) -> bool {
        let src = self.filters.source.trim().to_ascii_lowercase();
        match src.as_str() {
            "uwp" => true,
            "apps" | "all" | "desktop+uwp" | "desktop_uwp" | "start_menu" | "both" => {
                self.filters.include_uwp
            }
            _ => false,
        }
    }

    /// 托盘一键切换“包含微软商店应用 (UWP)”：返回切换后的启用状态。
    pub fn toggle_uwp_source(&mut self) -> bool {
        if self.should_scan_uwp() {
            let src = self.filters.source.trim().to_ascii_lowercase();
            if src == "desktop+uwp" || src == "desktop_uwp" || src == "uwp" {
                self.filters.source = "desktop".to_string();
            } else {
                self.filters.include_uwp = false;
            }
            false
        } else {
            let src = self.filters.source.trim().to_ascii_lowercase();
            if src.is_empty() || src == "desktop" {
                self.filters.source = "desktop+uwp".to_string();
            }
            self.filters.include_uwp = true;
            true
        }
    }

    pub fn is_excluded(&self, name: &str) -> bool {
        let lower = name.to_lowercase();
        self.filters
            .exclude_keywords
            .iter()
            .any(|kw| !kw.is_empty() && lower.contains(&kw.to_lowercase()))
    }

    pub fn is_hidden(&self, name: &str) -> bool {
        self.filters
            .hidden_apps
            .iter()
            .any(|h| h.eq_ignore_ascii_case(name))
    }

    pub fn hidden_apps(&self) -> &[String] {
        &self.filters.hidden_apps
    }

    pub fn hide_app(&mut self, name: &str) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty() || self.is_hidden(trimmed) {
            return false;
        }
        self.filters.hidden_apps.push(trimmed.to_string());
        true
    }

    pub fn unhide_app(&mut self, name: &str) -> bool {
        let before = self.filters.hidden_apps.len();
        self.filters
            .hidden_apps
            .retain(|h| !h.eq_ignore_ascii_case(name.trim()));
        self.filters.hidden_apps.len() != before
    }

    pub fn clear_hidden_apps(&mut self) -> usize {
        let count = self.filters.hidden_apps.len();
        self.filters.hidden_apps.clear();
        count
    }

    pub fn toggle_favorite(&mut self, name: &str) -> bool {
        if let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name))
        {
            self.favorites.apps.remove(pos);
            false
        } else {
            self.favorites.apps.push(name.to_string());
            true
        }
    }

    pub fn move_favorite_up(&mut self, name: &str) -> bool {
        let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name.trim()))
        else {
            return false;
        };
        if pos == 0 {
            return false;
        }
        self.favorites.apps.swap(pos, pos - 1);
        true
    }

    pub fn move_favorite_down(&mut self, name: &str) -> bool {
        let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name.trim()))
        else {
            return false;
        };
        if pos + 1 >= self.favorites.apps.len() {
            return false;
        }
        self.favorites.apps.swap(pos, pos + 1);
        true
    }

    pub fn move_favorite_to_top(&mut self, name: &str) -> bool {
        let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name.trim()))
        else {
            return false;
        };
        if pos == 0 {
            return false;
        }
        let item = self.favorites.apps.remove(pos);
        self.favorites.apps.insert(0, item);
        true
    }

    pub fn move_favorite_to_bottom(&mut self, name: &str) -> bool {
        let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name.trim()))
        else {
            return false;
        };
        if pos + 1 >= self.favorites.apps.len() {
            return false;
        }
        let item = self.favorites.apps.remove(pos);
        self.favorites.apps.push(item);
        true
    }

    pub fn add_custom_app(&mut self, name: String, path: String, pin_to_favorites: bool) {
        if !self
            .custom_apps
            .iter()
            .any(|c| c.path.eq_ignore_ascii_case(&path))
        {
            self.custom_apps.push(CustomAppConfig {
                name: name.clone(),
                path,
            });
        }
        if pin_to_favorites
            && !self
                .favorites
                .apps
                .iter()
                .any(|f| f.eq_ignore_ascii_case(&name))
        {
            self.favorites.apps.push(name);
        }
    }

    pub fn remove_custom_app(&mut self, target_path: &str, name: &str) -> bool {
        let before = self.custom_apps.len();
        self.custom_apps.retain(|c| {
            let expanded = expand_env_vars(&c.path);
            !expanded.eq_ignore_ascii_case(target_path) && !c.path.eq_ignore_ascii_case(target_path)
        });
        let removed = self.custom_apps.len() != before;
        if removed {
            self.favorites.apps.retain(|f| !f.eq_ignore_ascii_case(name));
        }
        removed
    }

    pub fn remove_custom_app_at(&mut self, idx: usize) -> Option<String> {
        if idx >= self.custom_apps.len() {
            return None;
        }
        let removed = self.custom_apps.remove(idx);
        let raw_name = removed.name.trim();
        let display_name = if raw_name.is_empty() {
            custom_app_display_name(&removed)
        } else {
            raw_name.to_string()
        };
        if !raw_name.is_empty()
            && !self
                .custom_apps
                .iter()
                .any(|c| c.name.trim().eq_ignore_ascii_case(raw_name))
        {
            self.favorites
                .apps
                .retain(|f| !f.trim().eq_ignore_ascii_case(raw_name));
        }
        Some(display_name)
    }
}

pub fn custom_app_display_name(entry: &CustomAppConfig) -> String {
    let trimmed = entry.name.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    let raw_path = entry.path.trim();
    if raw_path.is_empty() {
        return "未命名快捷方式".to_string();
    }
    if raw_path.to_ascii_lowercase().starts_with("shell:appsfolder\\") {
        let leaf = raw_path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .trim();
        return if leaf.is_empty() {
            "未命名快捷方式".to_string()
        } else {
            leaf.to_string()
        };
    }
    let expanded = expand_env_vars(raw_path);
    let path = Path::new(&expanded);
    path.file_stem()
        .or_else(|| path.file_name())
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "未命名快捷方式".to_string())
}
