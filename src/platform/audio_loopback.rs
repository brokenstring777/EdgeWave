//! 按需 WASAPI 系统音频回环采集（仅在展开、有活跃音乐、开启频谱且非省电/减弱动效时启动）。
//!
//! 线程安全与资源铁律：
//! - 独立 MTA 线程（`COINIT_MULTITHREADED`），退出或停采时彻底释放 `IAudioClient` 等全部 COM 对象；
//! - 共享极短锁快照 `Arc<Mutex<SpectrumSnapshot>>` 供 UI 按需读取，绝不向 UI 投递高频 `AppEvent`；
//! - `AUDCLNT_E_DEVICE_INVALIDATED` 有界退避重连（最多 3 次：250/500/1000 ms）；
//! - 独占模式或异常声卡导致 `Initialize` 失败时记单次日志并静默降级，绝不死循环重试。

mod pcm;
use self::pcm::WAVE_FORMAT_EXTENSIBLE;
#[cfg(test)]
use self::pcm::{WAVE_FORMAT_IEEE_FLOAT, WAVE_FORMAT_PCM};
pub use self::pcm::{
    convert_interleaved_to_mono_f32, decode_format_tag, RetryBackoff, SampleEncoding,
};

use crate::core::logger;
use crate::core::spectrum::{SpectrumAnalyzer, SpectrumSnapshot, SPECTRUM_BANDS};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::GUID;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};

const POLL_INTERVAL: Duration = Duration::from_millis(16);
const SILENCE_TIMEOUT: Duration = Duration::from_millis(40);
const SHUTDOWN_JOIN_BOUND: Duration = Duration::from_millis(300);
/// 共享模式 100ms 缓冲（单位：100ns）。
const BUFFER_DURATION_HNS: i64 = 1_000_000;

const KSDATAFORMAT_SUBTYPE_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

pub type SharedSpectrum = Arc<Mutex<SpectrumSnapshot>>;

/// WASAPI 回环采集线程句柄；`shutdown` 或 `Drop` 在 300 ms 有界时间内收口。
pub struct AudioLoopbackHandle {
    stop: Arc<AtomicBool>,
    shared: SharedSpectrum,
    done_rx: Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl AudioLoopbackHandle {
    pub fn spawn() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(SpectrumSnapshot::default()));
        let (done_tx, done_rx) = mpsc::channel();
        let stop_bg = Arc::clone(&stop);
        let shared_bg = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("edgewave-wasapi-loopback".to_string())
            .spawn(move || {
                run_loopback_thread(stop_bg, shared_bg);
                let _ = done_tx.send(());
            })
            .ok();
        Self {
            stop,
            shared,
            done_rx,
            thread,
        }
    }

    /// 非阻塞读取最新频谱快照；锁被短暂占用时返回 `None` 避免卡顿 UI 线程。
    pub fn try_read_snapshot(&self) -> Option<SpectrumSnapshot> {
        self.shared.try_lock().ok().map(|g| *g)
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        let finished = match self.done_rx.recv_timeout(SHUTDOWN_JOIN_BOUND) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => true,
            Err(RecvTimeoutError::Timeout) => false,
        };
        if finished {
            if let Some(handle) = self.thread.take() {
                let _ = handle.join();
            }
        }
        if let Ok(mut guard) = self.shared.lock() {
            guard.active = false;
            guard.bands = [0.0; SPECTRUM_BANDS];
        }
    }
}

impl Drop for AudioLoopbackHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init_mta() -> Self {
        // SAFETY: 独立后台线程以 MTA 初始化 COM，并在线程退出时配对调用 CoUninitialize。
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: 与本线程上成功的 CoInitializeEx 配对。
            unsafe { CoUninitialize() };
        }
    }
}

struct CoMemFormatGuard(*mut WAVEFORMATEX);

impl Drop for CoMemFormatGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: 释放由 IAudioClient::GetMixFormat 分配的 COM 任务内存。
            unsafe { CoTaskMemFree(Some(self.0.cast())) };
            self.0 = std::ptr::null_mut();
        }
    }
}

struct ActiveCapture {
    audio_client: IAudioClient,
    capture_client: IAudioCaptureClient,
    sample_rate: u32,
    channels: usize,
    block_align: usize,
    encoding: SampleEncoding,
}

impl Drop for ActiveCapture {
    fn drop(&mut self) {
        // SAFETY: 停止流后再释放 COM 接口引用，确保音频端点立即空闲。
        unsafe {
            let _ = self.audio_client.Stop();
        }
    }
}

fn parse_mix_format(ptr: *const WAVEFORMATEX) -> Result<(u32, usize, usize, SampleEncoding), String> {
    if ptr.is_null() {
        return Err("混音格式指针为空".to_string());
    }
    // SAFETY: ptr 由刚成功返回的 IAudioClient::GetMixFormat 提供，生命周期受 CoMemFormatGuard 保护。
    unsafe {
        let fmt = &*ptr;
        let tag = fmt.wFormatTag;
        let bits = fmt.wBitsPerSample;
        let channels = fmt.nChannels as usize;
        let sample_rate = fmt.nSamplesPerSec;
        let block_align = fmt.nBlockAlign as usize;
        let (sub_float, sub_pcm) = if tag == WAVE_FORMAT_EXTENSIBLE
            && (fmt.cbSize as usize)
                >= std::mem::size_of::<WAVEFORMATEXTENSIBLE>()
                    .saturating_sub(std::mem::size_of::<WAVEFORMATEX>())
        {
            let ext = &*(ptr.cast::<WAVEFORMATEXTENSIBLE>());
            // SubFormat 可能位于 unaligned 位置，使用 read_unaligned 防止 UB。
            let sub = std::ptr::addr_of!(ext.SubFormat).read_unaligned();
            (
                sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
                sub == KSDATAFORMAT_SUBTYPE_PCM,
            )
        } else {
            (false, false)
        };
        let encoding = decode_format_tag(tag, bits, sub_float, sub_pcm).ok_or_else(|| {
            format!("不支持的 WASAPI 混音格式 (tag=0x{tag:04x}, bits={bits}, ch={channels})")
        })?;
        if channels == 0 || sample_rate == 0 || block_align == 0 {
            return Err("WASAPI 混音格式参数非法".to_string());
        }
        Ok((sample_rate, channels, block_align, encoding))
    }
}

fn open_default_loopback() -> Result<ActiveCapture, String> {
    // SAFETY: 本函数仅在 MTA 线程内调用标准 WASAPI 共享模式回环接口。
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("创建 MMDeviceEnumerator 失败: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("获取默认音频渲染端点失败: {e}"))?;
        let audio_client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("激活 IAudioClient 失败: {e}"))?;
        let mix_ptr = audio_client
            .GetMixFormat()
            .map_err(|e| format!("读取混音格式失败: {e}"))?;
        let _fmt_guard = CoMemFormatGuard(mix_ptr);
        let (sample_rate, channels, block_align, encoding) = parse_mix_format(mix_ptr)?;
        audio_client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                BUFFER_DURATION_HNS,
                0,
                mix_ptr,
                None,
            )
            .map_err(|e| format!("初始化 WASAPI 共享回环失败: {e}"))?;
        let capture_client: IAudioCaptureClient = audio_client
            .GetService()
            .map_err(|e| format!("获取 IAudioCaptureClient 失败: {e}"))?;
        audio_client
            .Start()
            .map_err(|e| format!("启动 WASAPI 回环流失败: {e}"))?;
        Ok(ActiveCapture {
            audio_client,
            capture_client,
            sample_rate,
            channels,
            block_align,
            encoding,
        })
    }
}

fn store_snapshot(shared: &SharedSpectrum, snapshot: SpectrumSnapshot) {
    if let Ok(mut guard) = shared.lock() {
        *guard = snapshot;
    }
}

fn wait_interruptible(stop: &AtomicBool, duration: Duration) -> bool {
    let deadline = Instant::now() + duration;
    while !stop.load(Ordering::Acquire) {
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        thread::sleep((deadline - now).min(Duration::from_millis(20)));
    }
    false
}

fn decide_open_failure_delay(reconnecting: bool, backoff: &mut RetryBackoff) -> Option<Duration> {
    if reconnecting {
        backoff.next_delay()
    } else {
        None
    }
}

fn run_loopback_thread(stop: Arc<AtomicBool>, shared: SharedSpectrum) {
    let _com = ComGuard::init_mta();
    let mut backoff = RetryBackoff::new();
    let mut reconnecting = false;
    let mut mono_buf: Vec<f32> = Vec::with_capacity(4096);

    while !stop.load(Ordering::Acquire) {
        let capture = match open_default_loopback() {
            Ok(c) => {
                reconnecting = false;
                backoff.reset();
                c
            }
            Err(err) => {
                if let Some(delay) = decide_open_failure_delay(reconnecting, &mut backoff) {
                    if !wait_interruptible(&stop, delay) {
                        break;
                    }
                    continue;
                }
                if reconnecting {
                    logger::warn(&format!(
                        "WASAPI 音频设备重连连续失败，已降级为静态呼吸微线: {err}"
                    ));
                } else {
                    logger::warn(&format!("WASAPI 音频回环不可用，已降级为静态呼吸微线: {err}"));
                }
                store_snapshot(
                    &shared,
                    SpectrumSnapshot {
                        bands: [0.0; SPECTRUM_BANDS],
                        active: false,
                        degraded: true,
                    },
                );
                return;
            }
        };

        let mut analyzer = SpectrumAnalyzer::new(capture.sample_rate);
        let mut last_tick = Instant::now();
        let mut last_audio_packet = Instant::now();
        let mut invalidated = false;

        while !stop.load(Ordering::Acquire) {
            let now = Instant::now();
            let dt = (now - last_tick).as_secs_f32().clamp(0.001, 0.25);
            last_tick = now;
            let mut got_packet = false;

            loop {
                // SAFETY: capture_client 在当前 ActiveCapture 存活期间有效。
                let packet_res = unsafe { capture.capture_client.GetNextPacketSize() };
                let packet_frames = match packet_res {
                    Ok(frames) => frames,
                    Err(err) if err.code() == AUDCLNT_E_DEVICE_INVALIDATED => {
                        invalidated = true;
                        break;
                    }
                    Err(_) => {
                        invalidated = true;
                        break;
                    }
                };
                if packet_frames == 0 {
                    break;
                }
                let mut data_ptr = std::ptr::null_mut();
                let mut frames_read = 0u32;
                let mut flags = 0u32;
                // SAFETY: 遵循 WASAPI GetBuffer -> 读取 -> ReleaseBuffer 严格配对协议。
                let get_res = unsafe {
                    capture.capture_client.GetBuffer(
                        &mut data_ptr,
                        &mut frames_read,
                        &mut flags,
                        None,
                        None,
                    )
                };
                match get_res {
                    Ok(()) => {
                        let is_silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                        if is_silent || data_ptr.is_null() {
                            analyzer.push_silence(frames_read as usize);
                        } else {
                            let byte_len = (frames_read as usize).saturating_mul(capture.block_align);
                            // SAFETY: GetBuffer 成功且非 silent 时 data_ptr 指向至少 frames_read * block_align 字节可读内存。
                            let slice = unsafe { std::slice::from_raw_parts(data_ptr, byte_len) };
                            convert_interleaved_to_mono_f32(
                                slice,
                                capture.channels,
                                capture.encoding,
                                &mut mono_buf,
                            );
                            analyzer.push_samples(&mono_buf);
                            got_packet = true;
                        }
                        unsafe {
                            let _ = capture.capture_client.ReleaseBuffer(frames_read);
                        }
                    }
                    Err(err) if err.code() == AUDCLNT_E_DEVICE_INVALIDATED => {
                        invalidated = true;
                        break;
                    }
                    Err(_) => {
                        break;
                    }
                }
            }

            if invalidated {
                break;
            }
            if got_packet {
                last_audio_packet = now;
            } else if now.duration_since(last_audio_packet) >= SILENCE_TIMEOUT {
                // 40 ms 无新音频包（含蓝牙 HFP 语音通话返回 0 字节），自动喂零平滑落回静息微线。
                let zero_frames = ((capture.sample_rate as f32) * dt).round() as usize;
                analyzer.push_silence(zero_frames.max(64));
            }

            let bands = analyzer.analyze(dt);
            store_snapshot(
                &shared,
                SpectrumSnapshot {
                    bands,
                    active: true,
                    degraded: false,
                },
            );
            thread::sleep(POLL_INTERVAL);
        }

        drop(capture);
        if stop.load(Ordering::Acquire) {
            break;
        }
        if invalidated {
            reconnecting = true;
            if let Some(delay) = backoff.next_delay() {
                if !wait_interruptible(&stop, delay) {
                    break;
                }
            } else {
                logger::warn("WASAPI 音频设备连续失效超过 3 次，已停止重试并降级为静态呼吸微线");
                store_snapshot(
                    &shared,
                    SpectrumSnapshot {
                        bands: [0.0; SPECTRUM_BANDS],
                        active: false,
                        degraded: true,
                    },
                );
                return;
            }
        }
    }

    store_snapshot(
        &shared,
        SpectrumSnapshot {
            bands: [0.0; SPECTRUM_BANDS],
            active: false,
            degraded: false,
        },
    );
}

#[cfg(test)]
mod tests;
