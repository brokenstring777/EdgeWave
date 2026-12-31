//! M23 隐藏态显存分层休眠、锁屏/挂起即刻卸载与 `DEVICE_REMOVED` 全链路自愈协调模块。

use super::super::{WindowHost, TIMER_GPU_HIBERNATE};
use crate::core::gpu_lifecycle::{HibernationAction, RecoveryDecision};
use crate::core::logger;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{SetWindowRgn, HRGN};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer, ShowWindow, SW_HIDE};

/// 图形管线可卸载槽位集合，避免多参数传递并便于单测验证卸载顺序与幂等性。
pub(super) struct PipelineSlots<'a, G, T, S, D> {
    pub(super) glass: &'a mut Option<G>,
    pub(super) glass_init_attempted: &'a mut bool,
    pub(super) text: &'a mut Option<T>,
    pub(super) scrim: &'a mut Option<S>,
    pub(super) scrim_init_attempted: &'a mut bool,
    pub(super) device: &'a mut Option<D>,
}

/// 图形管线所有槽位的原子清零纯逻辑（按依赖逆序释放，便于单测验证连续两次深休眠清理零残留）。
pub(super) fn clear_pipeline_slots<G, T, S, D>(
    slots: PipelineSlots<'_, G, T, S, D>,
    mut on_clear_glass: impl FnMut(&mut G),
    mut on_clear_bitmaps: impl FnMut(),
    mut on_clear_scrim: impl FnMut(&mut S),
    mut on_detach_device: impl FnMut(&mut D),
) -> bool {
    let had_any = slots.device.is_some()
        || slots.glass.is_some()
        || slots.text.is_some()
        || slots.scrim.is_some();

    // 1. 先释放液态玻璃着色器与双纹理底图（含 M22 prev_*），避免悬挂引用旧 D3D11Device
    if let Some(g) = slots.glass.as_mut() {
        on_clear_glass(g);
    }
    *slots.glass = None;
    *slots.glass_init_attempted = false;

    // 2. 清理图标 GPU 位图与复用纯色画刷（重建后由 BitmapCache::get_or_load 从磁盘 PNG 懒恢复）
    on_clear_bitmaps();

    // 3. 释放 DirectWrite 文本缓存
    *slots.text = None;

    // 4. 释放底层羽化幕（ScrimOverlay::Drop 会销毁 HWND 与 mem_dc/DIB）
    if let Some(s) = slots.scrim.as_mut() {
        on_clear_scrim(s);
    }
    *slots.scrim = None;
    *slots.scrim_init_attempted = false;

    // 5. 先有序解绑 D2D/D3D11 与 DirectComposition Target，再彻底 Drop 旧设备
    if let Some(d) = slots.device.as_mut() {
        on_detach_device(d);
    }
    *slots.device = None;

    had_any
}

impl WindowHost {
    pub(in crate::render::window) fn arm_gpu_hibernate_timer(&mut self, delay_ms: u64) {
        let clamped = delay_ms.clamp(1, u32::MAX as u64) as u32;
        // SAFETY: 隐藏空闲期单次定时推进 Tier 2 轻裁剪与 Tier 3 深休眠，由主 UI 线程取消或重载。
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_GPU_HIBERNATE, clamped, None);
        }
        self.gpu_hibernate_timer_running = true;
    }

    pub(in crate::render::window) fn cancel_gpu_hibernate_timer(&mut self) {
        if self.gpu_hibernate_timer_running {
            // SAFETY: 取消隐藏态显存休眠定时器。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_GPU_HIBERNATE);
            }
            self.gpu_hibernate_timer_running = false;
        }
    }

    /// 面板展开或进入壁纸欣赏态时取消休眠定时器并通知状态机切回活跃态。
    pub(in crate::render::window) fn notify_visible_for_gpu_hibernation(&mut self) {
        self.cancel_gpu_hibernate_timer();
        self.gpu_hibernation.on_visible();
    }

    /// 面板完全收起隐藏（且未切回壁纸欣赏态）后武装 5 分钟轻裁剪定时器；
    /// 若尚未创建图形设备（冷启动或已深休眠），绝不启动多余定时器。
    pub(in crate::render::window) fn notify_hidden_for_gpu_hibernation(&mut self) {
        if self.app.is_visible() {
            return;
        }
        if self.device.is_none() {
            self.cancel_gpu_hibernate_timer();
            self.gpu_hibernation.on_deep_released();
            return;
        }
        let now = self.now_ms();
        if let Some(delay) = self.gpu_hibernation.on_hidden(now) {
            self.arm_gpu_hibernate_timer(delay);
        } else {
            self.cancel_gpu_hibernate_timer();
        }
    }

    /// `TIMER_GPU_HIBERNATE` 到期回调：推进 Tier 2 轻裁剪（5 分钟）或 Tier 3 深休眠（20 分钟）。
    pub(in crate::render::window) fn on_gpu_hibernate_timer(&mut self) {
        self.cancel_gpu_hibernate_timer();
        if self.app.is_visible() {
            self.gpu_hibernation.on_visible();
            return;
        }
        let now = self.now_ms();
        let (action, next_delay) = self.gpu_hibernation.on_idle_timer(now);
        match action {
            HibernationAction::None => {
                if let Some(delay) = next_delay {
                    self.arm_gpu_hibernate_timer(delay);
                }
            }
            HibernationAction::LightTrim => {
                self.perform_light_gpu_trim();
                if let Some(delay) = next_delay {
                    self.arm_gpu_hibernate_timer(delay);
                }
            }
            HibernationAction::DeepRelease => {
                self.teardown_graphics_pipeline("隐藏空闲 20 分钟深休眠");
            }
        }
    }

    /// Tier 2 轻裁剪（隐藏空闲 5 分钟）：清理全部图标 GPU 位图与折射底图并触发 DXGI Trim。
    pub(in crate::render::window) fn perform_light_gpu_trim(&mut self) {
        if self.app.is_visible() || self.device.is_none() {
            return;
        }
        self.bitmaps.clear();
        if let Some(glass) = &mut self.glass {
            glass.clear_backdrop();
        }
        if let Some(dev) = &self.device {
            dev.trim_gpu_memory();
        }
        logger::info("隐藏轻裁剪：已清理图标 GPU 位图与折射底图并触发 DXGI Trim");
    }

    /// 单一卸载真源（Tier 3 深休眠与设备丢失重置前清理）：严格按依赖逆序释放整条图形管线。
    pub(in crate::render::window) fn teardown_graphics_pipeline(&mut self, reason: &str) {
        self.cancel_gpu_hibernate_timer();
        self.pending_recovery_backdrop_refresh = false;
        crate::platform::wallpaper::release_live_strip_cache();
        let bitmaps = &mut self.bitmaps;
        let had_any = clear_pipeline_slots(
            PipelineSlots {
                glass: &mut self.glass,
                glass_init_attempted: &mut self.glass_init_attempted,
                text: &mut self.text,
                scrim: &mut self.scrim,
                scrim_init_attempted: &mut self.scrim_init_attempted,
                device: &mut self.device,
            },
            |g| g.clear_backdrop(),
            || bitmaps.clear(),
            |s| s.hide_and_release(),
            |d| d.detach_composition(),
        );

        self.last_region_rects.clear();
        self.last_interactive_rects.clear();
        self.last_region_origin = None;
        if had_any && !self.hwnd.0.is_null() {
            // SAFETY: 清除旧裁剪区域，防止后续重建若 Scrim 回退单窗口导致主窗口被旧区域裁切。
            unsafe {
                let _ = SetWindowRgn(self.hwnd, HRGN::default(), false);
            }
        }

        self.gpu_hibernation.on_deep_released();
        if had_any {
            logger::info(&format!(
                "隐藏深休眠：已卸载 GPU/DComp/DirectWrite/Scrim 管线 (原因={reason})"
            ));
        }
    }

    /// 锁屏（`WTS_SESSION_LOCK`）或系统挂起（`PBT_APMSUSPEND`）：
    /// 若面板可见则立即无动画收起（且不切回欣赏态），随后直接执行 Tier 3 深休眠卸载。
    pub(in crate::render::window) fn on_session_lock_or_suspend(&mut self, reason: &str) {
        if self.app.is_visible() {
            if self.app.is_expanded {
                self.finish_hide_panel_now_internal(0, false, true);
            }
            if self.app.is_ambient {
                self.hide_ambient_internal(true);
            }
        }
        let action = self
            .gpu_hibernation
            .on_session_lock_or_suspend(self.app.is_visible());
        if action == HibernationAction::DeepRelease || (!self.app.is_visible() && self.device.is_some()) {
            self.teardown_graphics_pipeline(reason);
        }
    }

    /// 解锁（`WTS_SESSION_UNLOCK`）：深休眠态绝不抢跑重建，仅刷新显示器拓扑；
    /// 若仍有常驻设备且探针异常则立即卸载（仅可见态走自愈重建）。
    pub(in crate::render::window) fn on_session_unlock(&mut self) {
        self.refresh_monitors();
        if self.device.as_ref().is_some_and(|d| !d.is_healthy()) {
            if self.app.is_visible() {
                let _ = self.recover_from_device_lost("解锁后设备丢失");
            } else {
                self.teardown_graphics_pipeline("解锁后设备丢失");
            }
        }
        if self.app.config.appearance.desktop_ambient && !self.app.is_visible() {
            self.watcher.reset_ambient_exposed();
        }
    }

    /// 睡眠唤醒（`PBT_APMRESUMEAUTOMATIC` / `PBT_APMRESUMESUSPEND`）：
    /// 刷新电源状态与显示器拓扑；若设备不健康则卸载，仅在可见态按自愈路径重建。
    pub(in crate::render::window) fn on_power_resume(&mut self) {
        self.refresh_power_status();
        self.refresh_monitors();
        if self.device.as_ref().is_some_and(|d| !d.is_healthy()) {
            if self.app.is_visible() {
                let _ = self.recover_from_device_lost("睡眠唤醒设备丢失");
            } else {
                self.teardown_graphics_pipeline("睡眠唤醒设备丢失");
            }
        }
        if self.app.config.appearance.desktop_ambient && !self.app.is_visible() {
            self.watcher.reset_ambient_exposed();
        }
    }

    /// `DEVICE_REMOVED` / `DEVICE_RESET` / `D2DERR_RECREATE_TARGET` 唯一自愈收敛入口。
    /// 仅在面板当前可见时重建；隐藏态仅做彻底卸载。
    pub(in crate::render::window) fn recover_from_device_lost(&mut self, reason: &str) -> bool {
        self.recover_from_device_lost_ex(reason, false)
    }

    /// 可见态图形管线不可用/熔断/冷初始化失败时的安全隐藏收口，避免残留全透明置顶吃点击窗口。
    pub(in crate::render::window) fn abort_visible_on_graphics_unavailable(&mut self) {
        if !self.app.is_visible() {
            return;
        }
        let was_expanded = self.app.is_expanded;
        self.stop_anim_timer();
        self.stop_ambient_clock_timer();
        self.cancel_folder_hover_timer();
        self.cancel_record_done_timer();
        self.cancel_wallpaper_backdrop_timer();
        self.cancel_toast_dismiss_timer();
        self.cancel_list_scroll_cue_timer();
        self.pending_hide = None;
        self.dirty = false;
        self.tracking_mouse = false;
        self.unlock_drag_auto_hide();
        self.app.on_hide();
        self.app.panel_pinned = false;
        self.watcher.set_panel_pinned(false);
        if was_expanded {
            self.watcher
                .update_expanded(false, (0, 0, 0, 0), 0, Some(false));
        }
        self.update_wallpaper_poll_timer();
        self.update_live_backdrop_timer();
        self.last_region_rects.clear();
        self.last_interactive_rects.clear();
        self.last_region_origin = None;
        self.set_window_activatable(false);
        self.prev_foreground_hwnd = HWND::default();
        if let Some(scrim) = &mut self.scrim {
            scrim.hide();
        }
        // SAFETY: 图形管线不可用时强制隐藏主窗口，防止全透明置顶窗口持续拦截边缘鼠标点击。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    /// 内部自愈入口：`force_rebuild = true` 用于即将展开前的健康探针（此时 `app.is_visible()` 尚未置位）。
    pub(super) fn recover_from_device_lost_ex(&mut self, reason: &str, force_rebuild: bool) -> bool {
        let now = self.now_ms();
        if self.device_recovery.begin_attempt(now) == RecoveryDecision::CooldownActive {
            self.log_recovery_cooldown_if_due(now, reason);
            if self.device.is_some() {
                self.teardown_graphics_pipeline("设备丢失熔断卸载");
            }
            if self.app.is_visible() {
                self.abort_visible_on_graphics_unavailable();
            }
            return false;
        }

        logger::warn(&format!(
            "检测到图形设备丢失，执行整管线卸载并按需重建 (原因={reason})"
        ));
        self.teardown_graphics_pipeline(reason);

        if !force_rebuild && !self.app.is_visible() {
            return false;
        }
        if !self.init_graphics_pipeline_cold() {
            if self.app.is_visible() {
                self.abort_visible_on_graphics_unavailable();
            }
            return false;
        }
        let _ = self.ensure_glass_ready();
        self.update_live_backdrop_timer();
        if self.app.is_visible()
            && self.app.effective_glass_density().allows_backdrop_capture()
            && self.glass.is_some()
        {
            self.pending_recovery_backdrop_refresh = true;
        }
        true
    }

    /// 设备自愈后在安全时机补刷一次折射底图（带重入锁防死循环；排除捕获不可用时回退防抖定时器）。
    pub(in crate::render::window) fn flush_recovery_backdrop_refresh(&mut self) {
        if !self.pending_recovery_backdrop_refresh || self.in_recovery_backdrop_refresh {
            return;
        }
        self.pending_recovery_backdrop_refresh = false;
        if !self.app.is_visible()
            || !self.app.effective_glass_density().allows_backdrop_capture()
            || !self.glass.as_ref().is_some_and(|g| !g.has_backdrop())
        {
            return;
        }
        self.in_recovery_backdrop_refresh = true;
        let _ = self.refresh_backdrop_if_visible_ex(false, true, false);
        self.in_recovery_backdrop_refresh = false;
        if self.glass.as_ref().is_some_and(|g| !g.has_backdrop()) {
            self.schedule_wallpaper_backdrop_refresh();
        }
    }

    pub(super) fn log_recovery_cooldown_if_due(&mut self, now_ms: u64, reason: &str) {
        if self.device_recovery.should_log_cooldown(now_ms) {
            let remain_s = self
                .device_recovery
                .cooldown_remaining_ms(now_ms)
                .div_ceil(1000);
            logger::warn(&format!(
                "图形设备自愈处于 30s 冷却熔断期（剩余约 {remain_s}s，原因={reason}），暂缓重建以防死循环"
            ));
        }
    }
}
