//! 更新状态与错误提示的双语用户可见文案（从 `texts.rs` 拆分以维持体量预算）。

use crate::core::i18n::UiLang;
use crate::core::updater::{FallbackReason, SemVer, UpdateErrorKind, UpdateStatus};

/// 更新错误类型的中英双语用户可见提示。
pub fn update_error_text(kind: UpdateErrorKind, lang: UiLang) -> &'static str {
    match (kind, lang) {
        (UpdateErrorKind::Network, UiLang::ZhCn) => "网络连接失败，请稍后重试",
        (UpdateErrorKind::Network, UiLang::EnUs) => "Network error. Please try again later.",
        (UpdateErrorKind::RedirectDisallowed, UiLang::ZhCn) => "下载地址不在白名单内，已中止更新",
        (UpdateErrorKind::RedirectDisallowed, UiLang::EnUs) => "Download redirect blocked by allowlist",
        (UpdateErrorKind::ParseFailed, UiLang::ZhCn) => "更新信息解析失败",
        (UpdateErrorKind::ParseFailed, UiLang::EnUs) => "Failed to parse update information",
        (UpdateErrorKind::ChecksumMismatch, UiLang::ZhCn) => "SHA-256 校验失败，已中止更新",
        (UpdateErrorKind::ChecksumMismatch, UiLang::EnUs) => "SHA-256 checksum mismatch; update aborted",
        (UpdateErrorKind::ExtractFailed, UiLang::ZhCn) => "解压更新包失败",
        (UpdateErrorKind::ExtractFailed, UiLang::EnUs) => "Failed to extract the update package",
        (UpdateErrorKind::ReplaceFailed, UiLang::ZhCn) => "替换程序文件失败，已回滚",
        (UpdateErrorKind::ReplaceFailed, UiLang::EnUs) => "Failed to replace the application; rolled back",
        (UpdateErrorKind::Cancelled, UiLang::ZhCn) => "更新已取消",
        (UpdateErrorKind::Cancelled, UiLang::EnUs) => "Update cancelled",
    }
}

/// 降级原因的双语短标签。
fn fallback_reason_label(reason: FallbackReason, lang: UiLang) -> &'static str {
    match (reason, lang) {
        (FallbackReason::PackageManager, UiLang::ZhCn) => "包管理器托管目录",
        (FallbackReason::PackageManager, UiLang::EnUs) => "package-managed folder",
        (FallbackReason::ReadOnlyDir, UiLang::ZhCn) => "只读目录",
        (FallbackReason::ReadOnlyDir, UiLang::EnUs) => "read-only folder",
    }
}

/// 设置页第 3 页「版本与更新」卡片的动态状态描述（中英双语）。
pub fn update_status_note(status: &UpdateStatus, lang: UiLang) -> String {
    match (status, lang) {
        (UpdateStatus::Idle, UiLang::ZhCn) => "尚未检查更新".to_string(),
        (UpdateStatus::Idle, UiLang::EnUs) => "Not checked yet".to_string(),
        (UpdateStatus::Checking { .. }, UiLang::ZhCn) => "正在检查更新…".to_string(),
        (UpdateStatus::Checking { .. }, UiLang::EnUs) => "Checking for updates…".to_string(),
        (UpdateStatus::UpToDate { current, latest }, UiLang::ZhCn) => {
            uptodate_text(*current, *latest, UiLang::ZhCn)
        }
        (UpdateStatus::UpToDate { current, latest }, UiLang::EnUs) => {
            uptodate_text(*current, *latest, UiLang::EnUs)
        }
        (UpdateStatus::Available { version }, UiLang::ZhCn) => {
            format!("发现新版本 {}", version.tag())
        }
        (UpdateStatus::Available { version }, UiLang::EnUs) => {
            format!("New version {} is available", version.tag())
        }
        (UpdateStatus::Downloading { version, progress_pct }, UiLang::ZhCn) => match progress_pct {
            Some(pct) => format!("正在下载 {} ({pct}%)…", version.tag()),
            None => format!("正在下载 {}…", version.tag()),
        },
        (UpdateStatus::Downloading { version, progress_pct }, UiLang::EnUs) => match progress_pct {
            Some(pct) => format!("Downloading {} ({pct}%)…", version.tag()),
            None => format!("Downloading {}…", version.tag()),
        },
        (UpdateStatus::Verifying { version }, UiLang::ZhCn) => {
            format!("正在校验 {}…", version.tag())
        }
        (UpdateStatus::Verifying { version }, UiLang::EnUs) => {
            format!("Verifying {}…", version.tag())
        }
        (UpdateStatus::FallbackDownloaded { version, reason, .. }, UiLang::ZhCn) => format!(
            "已下载并校验至下载目录：{}（{}）",
            version.tag(),
            fallback_reason_label(*reason, lang)
        ),
        (UpdateStatus::FallbackDownloaded { version, reason, .. }, UiLang::EnUs) => format!(
            "Downloaded and verified {} to Downloads ({})",
            version.tag(),
            fallback_reason_label(*reason, lang)
        ),
        (UpdateStatus::Restarting { version }, UiLang::ZhCn) => {
            format!("正在重启以应用 {}…", version.tag())
        }
        (UpdateStatus::Restarting { version }, UiLang::EnUs) => {
            format!("Restarting to apply {}…", version.tag())
        }
        (UpdateStatus::Failed { kind }, _) => update_error_text(*kind, lang).to_string(),
    }
}

/// 「已是最新」提示文案（中英双语）。
///
/// - `current == latest`：当前确实是线上最新版本，保持既有清晰表述。
/// - `current > latest`：本地版本高于线上最新（如本地为开发/内测构建），
///   必须明确区分「已是最新」与「高于线上最新」，避免用户误判需要降级或版本异常。
fn uptodate_text(current: SemVer, latest: SemVer, lang: UiLang) -> String {
    if current == latest {
        match lang {
            UiLang::ZhCn => format!("当前已是最新版本 {}", current.tag()),
            UiLang::EnUs => format!("You're on the latest version {}", current.tag()),
        }
    } else {
        match lang {
            UiLang::ZhCn => format!(
                "当前版本 {} 已高于线上最新 {}",
                current.tag(),
                latest.tag()
            ),
            UiLang::EnUs => format!(
                "Current {} is newer than latest release {}",
                current.tag(),
                latest.tag()
            ),
        }
    }
}

/// 手动检查发现新版本时的轻提示。
pub fn update_available_toast(version: SemVer, lang: UiLang) -> String {
    match lang {
        UiLang::ZhCn => format!("发现新版本 {}", version.tag()),
        UiLang::EnUs => format!("New version {} is available", version.tag()),
    }
}

/// 手动检查已是最新版本（或本地版本高于线上最新）时的轻提示。
pub fn update_uptodate_toast(current: SemVer, latest: SemVer, lang: UiLang) -> String {
    uptodate_text(current, latest, lang)
}

/// 只读/包管理器托管目录降级完成后的双语 Toast（说明原因并提示手动覆盖）。
pub fn update_fallback_toast(reason: FallbackReason, lang: UiLang) -> &'static str {
    match (reason, lang) {
        (FallbackReason::PackageManager, UiLang::ZhCn) => {
            "当前为包管理器托管目录，已下载并校验新版压缩包，请在资源管理器中手动覆盖安装"
        }
        (FallbackReason::PackageManager, UiLang::EnUs) => {
            "Package-managed folder: verified update package saved to Downloads; replace manually from Explorer"
        }
        (FallbackReason::ReadOnlyDir, UiLang::ZhCn) => {
            "当前为只读目录，已下载并校验新版压缩包，请在资源管理器中手动覆盖安装"
        }
        (FallbackReason::ReadOnlyDir, UiLang::EnUs) => {
            "Read-only folder: verified update package saved to Downloads; replace manually from Explorer"
        }
    }
}
