//! 动态壁纸实时折射窄条的 BGRA 帧缓冲回收池。
//!
//! `200 ms` 极速档下抓帧频率可达 5 FPS，若每帧都向堆申请并释放整块连续内存
//! （千万级字节），会持续制造大块堆分配/释放抖动。此处用一个上限固定为 2 块的
//! 轻量回收池承接「抓帧 → 上传 GPU → 归还」链路上的帧缓冲，实现稳态零分配。
//!
//! 清池语义为「卸载（disarm）」：清池后池进入未武装状态，此后归还的帧缓冲一律
//! 直接释放，绝不重新驻留；下一次真正取用缓冲时自动重新武装。这样即使隐藏/收起
//! 之后仍有在途帧迟到，也不会在面板已收起的状态下留下大块内存驻留。
//!
//! 本模块零 `unsafe`、零 `windows` 导入，可脱离 Win32 直接单测。

use std::sync::Mutex;

/// 回收池内允许同时驻留的缓冲块数上限（固定 `<= 2`）。
///
/// 上限取 2 是为了在「抓帧线程与 UI 线程同一时刻各持有一块」时仍能完全复用，
/// 同时确保绝不无限囤积大块内存；超出上限的缓冲直接释放。
pub const LIVE_STRIP_BGRA_POOL_MAX: usize = 2;

/// 帧缓冲回收池状态（`armed=false` 表示已卸载，归还一律直接释放）。
struct BgraPool {
    armed: bool,
    buffers: Vec<Vec<u8>>,
}

/// 全局帧缓冲回收池（抓帧线程写入、UI 线程归还，Mutex 仅持锁极短时间）。
static LIVE_STRIP_BGRA_POOL: Mutex<BgraPool> = Mutex::new(BgraPool {
    armed: false,
    buffers: Vec::new(),
});

/// 取出可复用的帧缓冲：优先从池中弹出 `capacity() >= byte_len` 的缓冲并原地复用，
/// 容量不符或池空时才真正向堆申请新内存。
///
/// 复用语义等价于「原地 `clear()` + `resize(byte_len, 0)`」：返回缓冲的 `len()`
/// 恒等于 `byte_len`，容量与分配指针在同尺寸复用时保持稳定。
pub fn take_reusable_bgra(byte_len: usize) -> Vec<u8> {
    if byte_len == 0 {
        return Vec::new();
    }
    let mut pool = LIVE_STRIP_BGRA_POOL.lock().unwrap_or_else(|e| e.into_inner());
    // 真正取用缓冲即视为新一轮抓帧开始：重新武装回收池。
    pool.armed = true;
    let Some(index) = pool.buffers.iter().position(|buf| buf.capacity() >= byte_len) else {
        return vec![0u8; byte_len];
    };
    let mut buf = pool.buffers.swap_remove(index);
    // 同尺寸复用：仅截断长度，容量与指针完全不变，且不产生整块清零开销。
    // 容量不足时只补齐差额（调用方随后会以 `copy_from_slice` 覆盖全部字节）。
    if buf.len() > byte_len {
        buf.truncate(byte_len);
    } else if buf.len() < byte_len {
        buf.resize(byte_len, 0);
    }
    buf
}

/// 归还已消费的帧缓冲；池已满（`<= 2` 块上限）、池已卸载或缓冲为空时直接释放。
pub fn recycle_live_strip_bgra(buf: Vec<u8>) {
    if buf.is_empty() {
        return;
    }
    let mut pool = LIVE_STRIP_BGRA_POOL.lock().unwrap_or_else(|e| e.into_inner());
    if !pool.armed || pool.buffers.len() >= LIVE_STRIP_BGRA_POOL_MAX {
        return;
    }
    pool.buffers.push(buf);
}

/// 清空并卸载回收池（面板隐藏、停用实时刷新、深休眠、退出与抓帧线程自毁时调用）：
/// 池内缓冲立即释放，且此后归还的在途帧缓冲一律直接释放，保证 0 字节滞留。
pub fn clear_live_strip_bgra_pool() {
    let mut pool = LIVE_STRIP_BGRA_POOL.lock().unwrap_or_else(|e| e.into_inner());
    pool.armed = false;
    pool.buffers.clear();
}

/// 当前池内驻留的缓冲块数（供单测使用）。
#[cfg(test)]
pub fn live_strip_bgra_pool_len() -> usize {
    LIVE_STRIP_BGRA_POOL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .buffers
        .len()
}

/// RAII 守卫：作用域结束时把已消费的 BGRA 帧缓冲归还回收池。
///
/// 用于保证「正常上传完 GPU 纹理」与「因过期/隐藏/遮挡/上传失败早退」等
/// **所有** 退出路径都 100% 归还缓冲，不依赖调用点手工回收。
pub struct LiveStripBgraGuard {
    buf: Option<Vec<u8>>,
}

impl LiveStripBgraGuard {
    /// 接管帧缓冲的所有权，作用域结束即归还回收池。
    pub fn new(buf: Vec<u8>) -> Self {
        Self { buf: Some(buf) }
    }

    /// 当前帧缓冲的字节视图（长度为 `w * h * 4`）。
    pub fn as_slice(&self) -> &[u8] {
        self.buf.as_deref().unwrap_or(&[])
    }
}

impl Drop for LiveStripBgraGuard {
    fn drop(&mut self) {
        if let Some(buf) = self.buf.take() {
            recycle_live_strip_bgra(buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    /// 池为进程级全局状态，单测串行执行以免相互干扰。
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn lock_pool() -> MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn pool_len() -> usize {
        live_strip_bgra_pool_len()
    }

    /// 同尺寸复用不重新分配：指针与容量稳定。
    #[test]
    fn same_size_reuse_keeps_pointer_and_capacity() {
        let _guard = lock_pool();
        clear_live_strip_bgra_pool();
        let first = take_reusable_bgra(4096);
        let ptr = first.as_ptr();
        let cap = first.capacity();
        recycle_live_strip_bgra(first);
        assert_eq!(pool_len(), 1);

        let second = take_reusable_bgra(4096);
        assert_eq!(second.as_ptr(), ptr, "同尺寸复用必须命中同一块分配");
        assert_eq!(second.capacity(), cap, "同尺寸复用必须保持容量");
        assert_eq!(second.len(), 4096);
        assert_eq!(pool_len(), 0, "取出后池内应为空");
    }

    /// 尺寸变化时安全扩容：新长度正确且不越界。
    #[test]
    fn size_change_grows_safely() {
        let _guard = lock_pool();
        clear_live_strip_bgra_pool();
        let small = take_reusable_bgra(1024);
        recycle_live_strip_bgra(small);

        let mut grown = take_reusable_bgra(8192);
        assert_eq!(grown.len(), 8192);
        assert!(grown.capacity() >= 8192);
        // 扩容后写入哨兵值，验证可安全覆写全部字节。
        grown.fill(0xAB);
        assert!(grown.iter().all(|b| *b == 0xAB));

        // 缩小时长度必须精确收缩到目标值。
        let shrunk = take_reusable_bgra(512);
        assert_eq!(shrunk.len(), 512);
    }

    /// 池上限 `<= 2` 生效：超出上限的缓冲被直接释放。
    #[test]
    fn pool_respects_max_capacity() {
        let _guard = lock_pool();
        clear_live_strip_bgra_pool();
        take_reusable_bgra(16);
        for _ in 0..5 {
            recycle_live_strip_bgra(vec![7u8; 256]);
        }
        assert_eq!(pool_len(), LIVE_STRIP_BGRA_POOL_MAX);
        assert!(pool_len() <= 2);
    }

    /// 空缓冲归还时被忽略，不占池位。
    #[test]
    fn empty_buffer_is_ignored() {
        let _guard = lock_pool();
        clear_live_strip_bgra_pool();
        take_reusable_bgra(16);
        recycle_live_strip_bgra(Vec::new());
        assert_eq!(pool_len(), 0);
    }

    /// 清空后池归零。
    #[test]
    fn clear_empties_pool() {
        let _guard = lock_pool();
        clear_live_strip_bgra_pool();
        take_reusable_bgra(16);
        recycle_live_strip_bgra(vec![1u8; 128]);
        recycle_live_strip_bgra(vec![2u8; 128]);
        assert_eq!(pool_len(), 2);
        clear_live_strip_bgra_pool();
        assert_eq!(pool_len(), 0);
    }

    /// 清池即卸载：此后归还的在途帧缓冲一律释放，绝不重新驻留。
    #[test]
    fn clear_disarms_pool_against_late_recycle() {
        let _guard = lock_pool();
        clear_live_strip_bgra_pool();
        take_reusable_bgra(16);
        recycle_live_strip_bgra(vec![5u8; 512]);
        assert_eq!(pool_len(), 1);

        clear_live_strip_bgra_pool();
        assert_eq!(pool_len(), 0);

        // 隐藏/收起后迟到的在途帧归还：不得重新驻留。
        recycle_live_strip_bgra(vec![6u8; 512]);
        assert_eq!(pool_len(), 0, "清池后归还的缓冲必须直接释放");
    }

    /// 再次取用缓冲会自动重新武装回收池，复用能力恢复。
    #[test]
    fn take_rearms_pool_after_clear() {
        let _guard = lock_pool();
        clear_live_strip_bgra_pool();
        let buf = take_reusable_bgra(2048);
        recycle_live_strip_bgra(buf);
        assert_eq!(pool_len(), 1, "重新取用后回收池必须恢复复用");
    }

    /// RAII 守卫在作用域结束时自动归还缓冲。
    #[test]
    fn guard_recycles_on_drop() {
        let _guard = lock_pool();
        clear_live_strip_bgra_pool();
        take_reusable_bgra(16);
        {
            let guard = LiveStripBgraGuard::new(vec![3u8; 64]);
            assert_eq!(guard.as_slice().len(), 64);
            assert_eq!(pool_len(), 0, "守卫存活期间不应提前归还");
        }
        assert_eq!(pool_len(), 1, "守卫析构后必须归还缓冲");
    }

    /// 零长度请求返回空缓冲且不入池。
    #[test]
    fn zero_length_request_returns_empty() {
        let _guard = lock_pool();
        clear_live_strip_bgra_pool();
        let buf = take_reusable_bgra(0);
        assert!(buf.is_empty());
        assert_eq!(pool_len(), 0);
    }

    /// `release_live_strip_cache()` 后池归零（面板隐藏 / 停用实时刷新 / 深休眠 / 退出路径）。
    #[test]
    fn release_live_strip_cache_empties_pool() {
        let _guard = lock_pool();
        clear_live_strip_bgra_pool();
        take_reusable_bgra(16);
        recycle_live_strip_bgra(vec![9u8; 2048]);
        recycle_live_strip_bgra(vec![9u8; 4096]);
        assert_eq!(pool_len(), 2);

        crate::platform::wallpaper::release_live_strip_cache();
        assert_eq!(pool_len(), 0, "释放实时窄条缓存后回收池必须归零");
    }
}
