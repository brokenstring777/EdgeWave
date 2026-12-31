//! WinHTTP 底层支撑：RAII 句柄守卫、HTTPS URL 拆分、GET 发送与响应头查询。

use crate::core::updater::UpdateErrorKind;
use std::ffi::c_void;
use std::ptr;
use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE,
};

/// RAII 托管 WinHTTP 句柄（session / connect / request），离开作用域自动关闭。
pub(super) struct HInternetGuard(pub(super) *mut c_void);

impl HInternetGuard {
    pub(super) fn new(raw: *mut c_void) -> Result<Self, UpdateErrorKind> {
        if raw.is_null() {
            Err(UpdateErrorKind::Network)
        } else {
            Ok(Self(raw))
        }
    }

    pub(super) fn raw(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for HInternetGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: 句柄由本守卫独占且非空，析构时配对关闭一次。
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

pub(super) fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 拆分已通过白名单校验的 HTTPS URL 为 `(host, path_with_query)`。
pub(super) fn split_https_url(url: &str) -> Result<(String, String), UpdateErrorKind> {
    let scheme_ok = url
        .get(..8)
        .is_some_and(|head| head.eq_ignore_ascii_case("https://"));
    if !scheme_ok {
        return Err(UpdateErrorKind::RedirectDisallowed);
    }
    let rest = &url[8..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let host = authority.split(':').next().unwrap_or(authority);
    if host.is_empty() {
        return Err(UpdateErrorKind::RedirectDisallowed);
    }
    let tail = &rest[authority_end..];
    let path = if tail.starts_with('/') {
        tail.to_string()
    } else if tail.is_empty() {
        "/".to_string()
    } else {
        format!("/{tail}")
    };
    Ok((host.to_string(), path))
}

/// 创建 connect + request 句柄：强制 TLS，禁用自动重定向，设置请求级接收超时。
pub(super) fn open_get(
    session: &HInternetGuard,
    host: &str,
    path: &str,
    receive_timeout_ms: i32,
) -> Result<(HInternetGuard, HInternetGuard), UpdateErrorKind> {
    let host_w = to_wide(host);
    // SAFETY: host_w 在调用期间存活；HTTPS 固定 443 端口、保留字参数为 0。
    let connect_raw = unsafe { WinHttpConnect(session.raw(), PCWSTR(host_w.as_ptr()), 443, 0) };
    let connect = HInternetGuard::new(connect_raw)?;
    let verb_w = to_wide("GET");
    let path_w = to_wide(path);
    // SAFETY: connect 有效；路径/动词缓冲在调用期间存活；WINHTTP_FLAG_SECURE 强制 HTTPS。
    let request_raw = unsafe {
        WinHttpOpenRequest(
            connect.raw(),
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    let request = HInternetGuard::new(request_raw)?;
    let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
    // SAFETY: request 有效；选项缓冲为 4 字节 DWORD，调用期间存活。
    unsafe {
        WinHttpSetOption(
            Some(request.raw() as *const c_void),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy.to_ne_bytes()),
        )
        .map_err(|_| UpdateErrorKind::Network)?;
        WinHttpSetTimeouts(request.raw(), 5000, 5000, 10_000, receive_timeout_ms)
            .map_err(|_| UpdateErrorKind::Network)?;
    }
    Ok((connect, request))
}

pub(super) fn send_get(request: &HInternetGuard) -> Result<(), UpdateErrorKind> {
    // SAFETY: request 有效；GET 无请求体，无额外请求头。
    unsafe {
        WinHttpSendRequest(request.raw(), None, None, 0, 0, 0)
            .map_err(|_| UpdateErrorKind::Network)?;
        WinHttpReceiveResponse(request.raw(), ptr::null_mut())
            .map_err(|_| UpdateErrorKind::Network)?;
    }
    Ok(())
}

pub(super) fn query_status(request: &HInternetGuard) -> Option<u32> {
    let mut status: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as u32;
    // SAFETY: 输出缓冲为 u32，长度为 4 字节；查询状态码数字形式。
    let res = unsafe {
        WinHttpQueryHeaders(
            request.raw(),
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast()),
            &mut len,
            ptr::null_mut(),
        )
    };
    res.ok().map(|_| status)
}

pub(super) fn query_content_length(request: &HInternetGuard) -> Option<u64> {
    let mut size: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as u32;
    // SAFETY: 输出缓冲为 u32；Content-Length 头在 32 MiB 上限场景下不会溢出 u32。
    let res = unsafe {
        WinHttpQueryHeaders(
            request.raw(),
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut size as *mut u32).cast()),
            &mut len,
            ptr::null_mut(),
        )
    };
    res.ok().map(|_| u64::from(size))
}

pub(super) fn query_location(request: &HInternetGuard) -> Option<String> {
    let mut len: u32 = 0;
    // SAFETY: 首次调用仅查询所需字节长度（返回 INSUFFICIENT_BUFFER 属预期）。
    let _ = unsafe {
        WinHttpQueryHeaders(
            request.raw(),
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            None,
            &mut len,
            ptr::null_mut(),
        )
    };
    if len == 0 {
        return None;
    }
    let mut buf: Vec<u16> = vec![0u16; (len as usize).div_ceil(2) + 1];
    let mut byte_len = (buf.len() * 2) as u32;
    // SAFETY: buf 容量不小于查询到的字节长度，调用期间存活。
    let res = unsafe {
        WinHttpQueryHeaders(
            request.raw(),
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            Some(buf.as_mut_ptr().cast()),
            &mut byte_len,
            ptr::null_mut(),
        )
    };
    if res.is_err() {
        return None;
    }
    let units = (byte_len as usize / 2).min(buf.len());
    let slice = &buf[..units];
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    Some(String::from_utf16_lossy(&slice[..end]).trim().to_string())
}
