//! 原生 WinHTTP HTTPS 客户端（零第三方依赖）：
//! - 强制 `WINHTTP_FLAG_SECURE`（绝不禁用证书校验）；
//! - 关闭自动重定向（`WINHTTP_OPTION_REDIRECT_POLICY_NEVER`），手动逐跳校验白名单；
//! - 响应体大小硬上限 + 分块读取 + 取消标志 + 流式 SHA-256 + 节流进度回调。

mod support;

use self::support::{
    open_get, query_content_length, query_location, query_status, send_get, split_https_url,
    to_wide, HInternetGuard,
};
use crate::core::updater::{
    parse_latest_tag_from_location, validate_allowed_download_url, SemVer, Sha256, UpdateErrorKind,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpOpen, WinHttpReadData, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
};

const MAX_REDIRECTS: u32 = 5;
const CHECK_RECEIVE_TIMEOUT_MS: i32 = 15_000;
const DOWNLOAD_RECEIVE_TIMEOUT_MS: i32 = 30_000;
const READ_CHUNK_BYTES: usize = 64 * 1024;
const PROGRESS_MIN_STEP_PCT: i32 = 5;
const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(150);

/// 打开 WinHTTP 会话：优先自动代理（WPAD/PAC），失败回退系统默认代理配置。
fn open_session() -> Result<HInternetGuard, UpdateErrorKind> {
    let ua = format!("EdgeWave/{}", env!("CARGO_PKG_VERSION"));
    let ua_w = to_wide(&ua);
    let ua_ptr = PCWSTR(ua_w.as_ptr());
    // SAFETY: ua_w 在调用期间保持存活；空代理名表示使用系统代理发现策略。
    let mut raw = unsafe {
        WinHttpOpen(
            ua_ptr,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if raw.is_null() {
        raw = unsafe {
            WinHttpOpen(
                ua_ptr,
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        };
    }
    let session = HInternetGuard::new(raw)?;
    // SAFETY: session 有效；固定 5s 解析/连接/发送、15s 响应超时。
    unsafe {
        WinHttpSetTimeouts(session.raw(), 5000, 5000, 10_000, CHECK_RECEIVE_TIMEOUT_MS)
            .map_err(|_| UpdateErrorKind::Network)?;
    }
    Ok(session)
}

/// 查询最新稳定版标签：仅请求 `/releases/latest`，读取重定向 `Location` 并交给纯逻辑解析。
/// 不下载任何多余 HTML；意外返回 200 或非重定向状态一律报错。
pub fn fetch_latest_tag(stop: &AtomicBool) -> Result<SemVer, UpdateErrorKind> {
    if stop.load(Ordering::Relaxed) {
        return Err(UpdateErrorKind::Cancelled);
    }
    let session = open_session()?;
    let (_connect, request) = open_get(
        &session,
        "github.com",
        "/brokenstring777/EdgeWave/releases/latest",
        CHECK_RECEIVE_TIMEOUT_MS,
    )?;
    if stop.load(Ordering::Relaxed) {
        return Err(UpdateErrorKind::Cancelled);
    }
    send_get(&request)?;
    let status = query_status(&request).ok_or(UpdateErrorKind::ParseFailed)?;
    match status {
        301 | 302 | 303 | 307 | 308 => {
            let location = query_location(&request).ok_or(UpdateErrorKind::ParseFailed)?;
            parse_latest_tag_from_location(&location)
        }
        200 => Err(UpdateErrorKind::ParseFailed),
        _ => Err(UpdateErrorKind::Network),
    }
}

/// 下载结果（内存字节 + 流式计算的 SHA-256 小写十六进制摘要）。
#[derive(Debug, Clone)]
pub struct DownloadedBlob {
    pub bytes: Vec<u8>,
    pub sha256_hex: String,
}

/// 下载受白名单约束的 HTTPS 文件：手动循环最多 5 次重定向，每一跳 `Location` 必须
/// 先通过 [`validate_allowed_download_url`]；响应体依据 `Content-Length` 与累计实读
/// 字节双重拦截上限；分块读取时检查取消标志并向流式 `Sha256` 喂数据。
pub fn download_bytes(
    url: &str,
    max_bytes: u64,
    stop: &AtomicBool,
    on_progress: &mut dyn FnMut(Option<u8>),
) -> Result<DownloadedBlob, UpdateErrorKind> {
    if !validate_allowed_download_url(url) {
        return Err(UpdateErrorKind::RedirectDisallowed);
    }
    let session = open_session()?;
    let mut current = url.to_string();
    let mut redirects = 0u32;

    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(UpdateErrorKind::Cancelled);
        }
        if !validate_allowed_download_url(&current) {
            return Err(UpdateErrorKind::RedirectDisallowed);
        }
        let (host, path) = split_https_url(&current)?;
        let (_connect, request) = open_get(&session, &host, &path, DOWNLOAD_RECEIVE_TIMEOUT_MS)?;
        send_get(&request)?;
        let status = query_status(&request).ok_or(UpdateErrorKind::Network)?;

        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            redirects += 1;
            if redirects > MAX_REDIRECTS {
                return Err(UpdateErrorKind::RedirectDisallowed);
            }
            let location =
                query_location(&request).ok_or(UpdateErrorKind::RedirectDisallowed)?;
            if !validate_allowed_download_url(&location) {
                return Err(UpdateErrorKind::RedirectDisallowed);
            }
            current = location;
            continue;
        }
        if status != 200 {
            return Err(UpdateErrorKind::Network);
        }

        let content_len = query_content_length(&request);
        if let Some(total) = content_len {
            if total > max_bytes {
                return Err(UpdateErrorKind::ParseFailed);
            }
        }
        let mut hasher = Sha256::new();
        let mut bytes: Vec<u8> =
            Vec::with_capacity(content_len.unwrap_or(0).min(max_bytes) as usize);
        let mut buf = vec![0u8; READ_CHUNK_BYTES];
        let mut last_report = Instant::now();
        let mut last_pct: i32 = -1;
        on_progress(Some(0));

        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(UpdateErrorKind::Cancelled);
            }
            let mut read: u32 = 0;
            // SAFETY: buf 长度 64 KiB 且存活；request 有效；read 为输出字节数。
            unsafe {
                WinHttpReadData(
                    request.raw(),
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut read,
                )
                .map_err(|_| UpdateErrorKind::Network)?;
            }
            if read == 0 {
                break;
            }
            let chunk = &buf[..read as usize];
            if bytes.len() as u64 + u64::from(read) > max_bytes {
                return Err(UpdateErrorKind::ParseFailed);
            }
            bytes.extend_from_slice(chunk);
            hasher.update(chunk);

            let now = Instant::now();
            match content_len.filter(|&total| total > 0) {
                Some(total) => {
                    let pct = ((bytes.len() as u64 * 100) / total).min(100) as i32;
                    if pct - last_pct >= PROGRESS_MIN_STEP_PCT
                        || now.duration_since(last_report) >= PROGRESS_MIN_INTERVAL
                    {
                        last_pct = pct;
                        last_report = now;
                        on_progress(Some(pct as u8));
                    }
                }
                None => {
                    if now.duration_since(last_report) >= PROGRESS_MIN_INTERVAL {
                        last_report = now;
                        on_progress(None);
                    }
                }
            }
        }
        on_progress(Some(100));
        return Ok(DownloadedBlob {
            bytes,
            sha256_hex: hasher.finalize_hex_lower(),
        });
    }
}
