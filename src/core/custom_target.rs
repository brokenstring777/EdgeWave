//! 自定义快捷方式白名单协议解析与分类（纯逻辑，零 `unsafe` / 零 `windows::`）。
//!
//! 仅允许 `https://`、`http://`、`ms-settings:` 三类 URI 直达，其余 `scheme:` 文本一律拒绝；
//! Windows 盘符路径与 UNC 路径优先按本地路径识别，避免误杀合法文件。

use crate::core::logger;

pub const MAX_CUSTOM_TARGET_BYTES: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllowedUriScheme {
    Https,
    Http,
    MsSettings,
}

impl AllowedUriScheme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Https => "https",
            Self::Http => "http",
            Self::MsSettings => "ms-settings",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomTargetKind {
    LocalPath,
    AllowedUri(AllowedUriScheme),
}

/// 仅当首尾成对为 `"` 且内部不含其他 `"` 时剥离外层双引号（兼容 Windows「复制为路径」）。
pub fn strip_outer_quotes(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
    {
        if !inner.contains('"') {
            return inner;
        }
    }
    trimmed
}

/// 先拦脏输入，再精确识别本地路径（允许外层成对双引号），最后按白名单严格校验 URI（严格拒绝引号）。
pub fn classify_custom_target(raw: &str) -> Result<CustomTargetKind, String> {
    let trimmed = check_common_target_base(raw)?;
    let unquoted = strip_outer_quotes(trimmed).trim();
    if !unquoted.is_empty() && !unquoted.contains('"') && !unquoted.contains('`') && is_local_path(unquoted) {
        return Ok(CustomTargetKind::LocalPath);
    }
    let (scheme, _) = parse_allowed_uri(trimmed)?;
    Ok(CustomTargetKind::AllowedUri(scheme))
}

/// 解析并规范化白名单 URI：仅 scheme 部分转小写，path/query/fragment 原样保留。
pub fn parse_allowed_uri(raw: &str) -> Result<(AllowedUriScheme, String), String> {
    let trimmed = check_common_target(raw)?;
    if trimmed.chars().any(|ch| ch == ' ' || ch.is_whitespace()) {
        return Err("链接包含空白字符".to_string());
    }
    if trimmed.contains('\\') {
        return Err("链接不允许包含反斜杠".to_string());
    }
    let Some(colon) = trimmed.find(':') else {
        return Err("链接缺少协议前缀".to_string());
    };
    let scheme_part = &trimmed[..colon];
    let rest = &trimmed[colon + 1..];
    let scheme = if scheme_part.eq_ignore_ascii_case("https") {
        AllowedUriScheme::Https
    } else if scheme_part.eq_ignore_ascii_case("http") {
        AllowedUriScheme::Http
    } else if scheme_part.eq_ignore_ascii_case("ms-settings") {
        AllowedUriScheme::MsSettings
    } else {
        return Err("协议不在白名单内（仅支持 https / http / ms-settings）".to_string());
    };
    match scheme {
        AllowedUriScheme::Https | AllowedUriScheme::Http => {
            let normalized_rest = validate_http_authority(rest)?;
            Ok((scheme, format!("{}:{}", scheme.as_str(), normalized_rest)))
        }
        AllowedUriScheme::MsSettings => {
            validate_ms_settings_rest(rest)?;
            Ok((scheme, format!("{}:{}", scheme.as_str(), rest)))
        }
    }
}

/// 日志脱敏：`http(s)` 仅保留 `scheme://host`，剥离 path/query/fragment；
/// `ms-settings:` 保留完整子页；本地路径走既有 `logger::redact_path`。
pub fn redact_target_for_log(raw: &str) -> String {
    let trimmed = raw.trim();
    let clean: String = trimmed
        .chars()
        .filter(|ch| !is_ascii_control(*ch))
        .collect();
    if let Some(colon) = clean.find(':') {
        let scheme = &clean[..colon];
        let rest = &clean[colon + 1..];
        if scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http") {
            let authority = rest
                .strip_prefix("//")
                .unwrap_or("")
                .split(['/', '\\', '?', '#'])
                .next()
                .unwrap_or("");
            let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
            let lower = if scheme.eq_ignore_ascii_case("https") {
                "https"
            } else {
                "http"
            };
            return if host.is_empty() {
                format!("{lower}://[redacted]")
            } else {
                format!("{lower}://{host}")
            };
        }
        if scheme.eq_ignore_ascii_case("ms-settings") {
            return format!("ms-settings:{rest}");
        }
    }
    logger::redact_path(raw)
}

fn is_ascii_control(ch: char) -> bool {
    let code = ch as u32;
    code <= 0x1F || code == 0x7F
}

fn check_common_target_base(raw: &str) -> Result<&str, String> {
    if raw.len() > MAX_CUSTOM_TARGET_BYTES {
        return Err("目标超出 2048 字节上限".to_string());
    }
    if raw.chars().any(is_ascii_control) {
        return Err("目标包含控制字符".to_string());
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("目标为空".to_string());
    }
    Ok(trimmed)
}

fn check_common_target(raw: &str) -> Result<&str, String> {
    let trimmed = check_common_target_base(raw)?;
    if trimmed.contains('"') || trimmed.contains('`') {
        return Err("目标包含非法引号".to_string());
    }
    Ok(trimmed)
}

/// Windows 盘符路径（`C:\...` / `D:/...`）、UNC（`\\server\share`）与无 `:` 的本地路径（支持外层成对双引号）。
pub fn is_local_path_target(raw: &str) -> bool {
    is_local_path(strip_outer_quotes(raw).trim())
}

fn is_local_path(raw: &str) -> bool {
    if raw.starts_with("\\\\") {
        return true;
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    !raw.contains(':')
}

fn validate_http_authority(rest: &str) -> Result<String, String> {
    let Some(after_slashes) = rest.strip_prefix("//") else {
        return Err("http/https 链接必须为 // 开头的完整地址".to_string());
    };
    let authority = after_slashes
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    if authority.is_empty() || authority.starts_with('/') {
        return Err("链接缺少有效主机名".to_string());
    }
    if authority.contains('@') {
        return Err("链接不允许包含用户信息 (@)".to_string());
    }
    let (host, port) = if let Some(bracket_end) = authority.strip_prefix('[').and_then(|s| s.find(']')) {
        let host = &authority[..=bracket_end + 1];
        let after_bracket = &authority[bracket_end + 2..];
        let port = if after_bracket.is_empty() {
            None
        } else if let Some(p) = after_bracket.strip_prefix(':') {
            Some(p)
        } else {
            return Err("IPv6 主机后存在非法字符".to_string());
        };
        (host, port)
    } else if let Some((h, p)) = authority.split_once(':') {
        (h, Some(p))
    } else {
        (authority, None)
    };
    if host.is_empty() {
        return Err("链接缺少有效主机名".to_string());
    }
    if host.starts_with('[') {
        let inner = host.trim_start_matches('[').trim_end_matches(']');
        if inner.is_empty()
            || !inner
                .chars()
                .all(|ch| ch.is_ascii_hexdigit() || matches!(ch, ':' | '.'))
        {
            return Err("IPv6 主机格式无效".to_string());
        }
    } else if !host
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
    {
        return Err("链接主机名格式无效".to_string());
    }
    if let Some(port) = port {
        if !port.chars().all(|ch| ch.is_ascii_digit())
            || port.parse::<u32>().map_or(true, |v| v == 0 || v > 65535)
        {
            return Err("链接端口格式无效".to_string());
        }
    }
    let host_lower = host.to_ascii_lowercase();
    let rest_lower_host = format!("//{host_lower}{}", &after_slashes[host.len()..]);
    Ok(rest_lower_host)
}

fn validate_ms_settings_rest(rest: &str) -> Result<(), String> {
    if rest.is_empty() {
        return Ok(());
    }
    if rest.starts_with("//") {
        return Err("ms-settings 子页不允许以 // 开头".to_string());
    }
    if !rest
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '/' | '.' | '?' | '=' | '&'))
    {
        return Err("ms-settings 子页包含非法字符".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
