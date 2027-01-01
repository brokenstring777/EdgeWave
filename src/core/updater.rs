//! 内置更新纯逻辑层（零 `unsafe` / 零 `windows::` 导入）：
//! 版本解析、GitHub 发布标签提取、HTTPS 域名与路径白名单、规范资产 URL、
//! 严格校验和解析、安装目录资格判定、24 小时自动检查判定与状态时间戳编解码。

pub mod sha256;
#[cfg(test)]
mod tests;

pub use self::sha256::Sha256;

use serde::{Deserialize, Serialize};
use std::fmt;

/// 官方仓库 `owner/repo`（更新检查与下载白名单的唯一真源）。
pub const OFFICIAL_REPO: &str = "brokenstring777/EdgeWave";
/// 官方发布页根地址（「打开发布页」按钮使用）。
pub const RELEASES_PAGE_URL: &str = "https://github.com/brokenstring777/EdgeWave/releases";
/// 自动检查更新的最小间隔（秒，24 小时）。
pub const AUTO_CHECK_INTERVAL_SEC: u64 = 86_400;
/// 官方 `SHA256SUMS.txt` 的响应体硬上限（16 KiB）。
pub const CHECKSUMS_MAX_BYTES: u64 = 16 * 1024;
/// 发布压缩包的响应体硬上限（32 MiB）。
pub const ZIP_MAX_BYTES: u64 = 32 * 1024 * 1024;
/// 发布压缩包内 `EdgeWave.exe` 的最小合法体积（512 KiB）。
pub const MIN_EXE_BYTES: u64 = 512 * 1024;
/// 发布压缩包内 `EdgeWave.exe` 的最大合法体积（32 MiB）。
pub const MAX_EXE_BYTES: u64 = 32 * 1024 * 1024;

const TAG_URL_PREFIX: &str = "https://github.com/brokenstring777/EdgeWave/releases/tag/";
const TAG_REL_PREFIX: &str = "/brokenstring777/EdgeWave/releases/tag/";

/// 配置项 `[updates]`（默认关闭自动检查，兼容旧版缺省配置）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct UpdateConfig {
    pub auto_check: bool,
}

/// 稳定的 `MAJOR.MINOR.PATCH` 版本号（派生 `Ord` 用于升级判定）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemVer {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// 解析稳定版标签：剥离可选前导 `v`/`V`，拒绝含 `-`（预发布）或 `+`（构建元数据）的标签，
    /// 严格要求 3 段纯 ASCII 十进制无符号整数。
    pub fn parse_stable(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.contains('-') || trimmed.contains('+') {
            return None;
        }
        let body = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        let mut parts = body.split('.');
        let major = parse_version_component(parts.next()?)?;
        let minor = parse_version_component(parts.next()?)?;
        let patch = parse_version_component(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }

    /// 规范标签形式：`vX.Y.Z`。
    pub fn tag(&self) -> String {
        format!("v{self}")
    }
}

fn parse_version_component(part: &str) -> Option<u32> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse::<u32>().ok()
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// 当前编译期版本（来自 `Cargo.toml` 的 `CARGO_PKG_VERSION`）。
pub fn current_version() -> SemVer {
    SemVer::parse_stable(env!("CARGO_PKG_VERSION")).unwrap_or(SemVer::new(0, 0, 0))
}

/// 由 `SHA256SUMS.txt` 解析出的两个期望摘要（均规范化为小写 64 位十六进制）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedReleaseHashes {
    pub zip_sha256: String,
    pub exe_sha256: String,
}

/// 只读降级（无法原地热替换）时的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallbackReason {
    /// 由 Scoop / WinGet / WindowsApps 等包管理器托管。
    PackageManager,
    /// 安装目录实际不可写（如受保护目录或 ACL 拒绝）。
    ReadOnlyDir,
}

/// 安装目录资格判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateApplyMode {
    /// 同卷原地替换当前可执行文件并重启接管。
    InPlaceReplace,
    /// 自动降级：复制校验通过的压缩包至用户下载目录供手动覆盖。
    Fallback(FallbackReason),
}

/// 类型化更新错误（用户可见文案由 `settings_ui/texts.rs` 中英双语托管）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateErrorKind {
    Network,
    RedirectDisallowed,
    ParseFailed,
    ChecksumMismatch,
    ExtractFailed,
    ReplaceFailed,
    Cancelled,
}

/// 更新流程状态机（宿主层在 UI 线程消费并同步到设置页与轻 Toast）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking {
        manual: bool,
    },
    UpToDate {
        /// 当前运行版本（编译期 `CARGO_PKG_VERSION`）。
        current: SemVer,
        /// 线上最新稳定版本。
        latest: SemVer,
    },
    Available {
        version: SemVer,
    },
    Downloading {
        version: SemVer,
        progress_pct: Option<u8>,
    },
    Verifying {
        version: SemVer,
    },
    FallbackDownloaded {
        version: SemVer,
        zip_path: String,
        reason: FallbackReason,
    },
    Restarting {
        version: SemVer,
    },
    Failed {
        kind: UpdateErrorKind,
    },
}

impl UpdateStatus {
    /// 是否处于检查/下载/校验/重启等不可重入阶段。
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking { .. }
                | Self::Downloading { .. }
                | Self::Verifying { .. }
                | Self::Restarting { .. }
        )
    }
}

/// 规范资产 URL 集合（由目标版本确定性构造）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAssetUrls {
    pub release_page: String,
    pub zip_url: String,
    pub checksums_url: String,
}

/// 由目标 `SemVer` 确定性构造发布页、压缩包与 `SHA256SUMS.txt` 的规范 URL。
pub fn build_release_asset_urls(version: SemVer) -> ReleaseAssetUrls {
    let tag = version.tag();
    ReleaseAssetUrls {
        release_page: format!("https://github.com/{OFFICIAL_REPO}/releases/tag/{tag}"),
        zip_url: format!(
            "https://github.com/{OFFICIAL_REPO}/releases/download/{tag}/EdgeWave-{tag}-windows-x64.zip"
        ),
        checksums_url: format!(
            "https://github.com/{OFFICIAL_REPO}/releases/download/{tag}/SHA256SUMS.txt"
        ),
    }
}

fn strip_ascii_case_prefix<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &s[prefix.len()..])
}

/// 从 `/releases/latest` 的 `Location` 响应头提取最新稳定版标签。
/// 仅接受官方仓库发布标签 URL（或等价站内相对路径），忽略尾斜杠/查询串/片段前先校验版本。
pub fn parse_latest_tag_from_location(location: &str) -> Result<SemVer, UpdateErrorKind> {
    let raw = location.trim();
    let mut body = raw.split(['?', '#']).next().unwrap_or("");
    while let Some(stripped) = body.strip_suffix('/') {
        body = stripped;
    }
    let tag = if let Some(rest) = strip_ascii_case_prefix(body, TAG_URL_PREFIX) {
        rest
    } else if let Some(rest) = body.strip_prefix(TAG_REL_PREFIX) {
        rest
    } else {
        return Err(UpdateErrorKind::ParseFailed);
    };
    if tag.is_empty() || tag.contains('/') {
        return Err(UpdateErrorKind::ParseFailed);
    }
    SemVer::parse_stable(tag).ok_or(UpdateErrorKind::ParseFailed)
}

/// 校验下载/重定向目标 URL：必须为 HTTPS，无空白/控制字符，authority 不含 `@`，
/// 且仅放行 4 个白名单 host（超集路径约束见函数体）。
pub fn validate_allowed_download_url(url: &str) -> bool {
    if url.is_empty()
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || !c.is_ascii())
    {
        return false;
    }
    let head = match url.get(..8) {
        Some(head) if head.eq_ignore_ascii_case("https://") => head,
        _ => return false,
    };
    let _ = head;
    let rest = &url[8..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let (host, port_ok) = match authority.split_once(':') {
        Some((host, port)) => (host, port == "443"),
        None => (authority, true),
    };
    if host.is_empty() || !port_ok {
        return false;
    }
    let path_and_more = &rest[authority_end..];
    if path_and_more.contains('\\') {
        return false;
    }
    let path = path_and_more
        .split(['?', '#'])
        .next()
        .unwrap_or(path_and_more);
    if path.split('/').any(|segment| segment == "..") {
        return false;
    }
    match host.to_ascii_lowercase().as_str() {
        "github.com" => path.starts_with("/brokenstring777/EdgeWave/"),
        "api.github.com" => path.starts_with("/repos/brokenstring777/EdgeWave/"),
        "objects.githubusercontent.com" | "release-assets.githubusercontent.com" => {
            path.starts_with('/')
        }
        _ => false,
    }
}

/// 严格解析 `SHA256SUMS.txt`：必须精确包含目标版本 ZIP 与包内 `EdgeWave.exe` 两行
/// （64 位十六进制，规范化为小写）；任一行格式非法、缺失目标或同名冲突均返回 `Err`。
pub fn parse_sha256sums(
    content: &str,
    target_ver: SemVer,
) -> Result<ExpectedReleaseHashes, UpdateErrorKind> {
    let tag = target_ver.tag();
    let zip_name = format!("EdgeWave-{tag}-windows-x64.zip");
    let exe_name = format!("EdgeWave-{tag}-windows-x64/EdgeWave.exe");
    let mut zip_sha: Option<String> = None;
    let mut exe_sha: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(name)) = (parts.next(), parts.next()) else {
            return Err(UpdateErrorKind::ParseFailed);
        };
        if parts.next().is_some() {
            return Err(UpdateErrorKind::ParseFailed);
        }
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(UpdateErrorKind::ParseFailed);
        }
        if name == zip_name {
            if zip_sha.is_some() {
                return Err(UpdateErrorKind::ParseFailed);
            }
            zip_sha = Some(hash.to_ascii_lowercase());
        } else if name == exe_name {
            if exe_sha.is_some() {
                return Err(UpdateErrorKind::ParseFailed);
            }
            exe_sha = Some(hash.to_ascii_lowercase());
        }
    }

    match (zip_sha, exe_sha) {
        (Some(zip_sha256), Some(exe_sha256)) => Ok(ExpectedReleaseHashes {
            zip_sha256,
            exe_sha256,
        }),
        _ => Err(UpdateErrorKind::ParseFailed),
    }
}

/// 安装目录资格判定：优先识别包管理器托管路径，其次判定实际可写性。
pub fn classify_install_dir(exe_path: &str, dir_writable: bool) -> UpdateApplyMode {
    const PACKAGE_MANAGER_MARKERS: [&str; 4] = [
        "\\scoop\\apps\\",
        "\\winget\\packages\\",
        "\\microsoft\\winget\\",
        "\\windowsapps\\",
    ];
    let normalized = exe_path.replace('/', "\\").to_ascii_lowercase();
    if PACKAGE_MANAGER_MARKERS
        .iter()
        .any(|marker| normalized.contains(marker))
    {
        return UpdateApplyMode::Fallback(FallbackReason::PackageManager);
    }
    if !dir_writable {
        return UpdateApplyMode::Fallback(FallbackReason::ReadOnlyDir);
    }
    UpdateApplyMode::InPlaceReplace
}

/// 自动检查更新资格：仅当开关开启且距上次检查满 24 小时（时钟回拨按 0 间隔安全跳过）。
pub fn should_auto_check(auto_check: bool, now_sec: u64, last_sec: u64) -> bool {
    auto_check && now_sec.saturating_sub(last_sec) >= AUTO_CHECK_INTERVAL_SEC
}

/// 编码更新时间戳状态文件（`update_state.txt`，仅含十进制 Unix 秒与换行）。
pub fn encode_update_state(timestamp_sec: u64) -> String {
    format!("{timestamp_sec}\n")
}

/// 解码更新时间戳状态文件；非法内容返回 `None` 由调用方按「从未检查」处理。
pub fn decode_update_state(content: &str) -> Option<u64> {
    let trimmed = content.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    trimmed.parse::<u64>().ok()
}
