//! 阶段 A：暂存目录 RAII 托管、下载 `SHA256SUMS.txt` 与 ZIP、压缩包 SHA-256 核验。

use super::super::winhttp;
use crate::core::logger;
use crate::core::updater::{
    build_release_asset_urls, parse_sha256sums, ExpectedReleaseHashes, SemVer, UpdateErrorKind,
    CHECKSUMS_MAX_BYTES, ZIP_MAX_BYTES,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// 暂存目录 RAII 守卫：任何退出路径（成功/失败/取消）都会清理 `%TEMP%\edgewave_upd_<ver>_<pid>`。
pub struct StagingDir {
    path: PathBuf,
}

impl StagingDir {
    pub fn create(version: SemVer) -> Result<Self, UpdateErrorKind> {
        let path = std::env::temp_dir().join(format!(
            "edgewave_upd_{}_{}",
            version.tag(),
            std::process::id()
        ));
        if path.exists() {
            let _ = fs::remove_dir_all(&path);
        }
        fs::create_dir_all(&path).map_err(|_| UpdateErrorKind::ExtractFailed)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for StagingDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// 已下载且通过压缩包 SHA-256 校验的暂存产物。
pub struct StagedUpdate {
    dir: StagingDir,
    pub zip_path: PathBuf,
    pub sums_path: PathBuf,
    pub expected: ExpectedReleaseHashes,
}

impl StagedUpdate {
    pub fn staging_path(&self) -> &Path {
        self.dir.path()
    }
}

/// 阶段 A：下载 `SHA256SUMS.txt` 与 ZIP，下载完毕立即比对压缩包 SHA-256；
/// 不一致直接报错并由 [`StagingDir`] 清理暂存目录，绝不解压。
pub fn stage_and_verify(
    version: SemVer,
    stop: &AtomicBool,
    on_progress: &mut dyn FnMut(Option<u8>),
    on_verifying: &mut dyn FnMut(),
) -> Result<StagedUpdate, UpdateErrorKind> {
    let urls = build_release_asset_urls(version);
    let dir = StagingDir::create(version)?;

    let sums = winhttp::download_bytes(
        &urls.checksums_url,
        CHECKSUMS_MAX_BYTES,
        stop,
        &mut |_| {},
    )?;
    let sums_text =
        String::from_utf8(sums.bytes).map_err(|_| UpdateErrorKind::ParseFailed)?;
    let expected = parse_sha256sums(&sums_text, version)?;

    if stop.load(Ordering::Relaxed) {
        return Err(UpdateErrorKind::Cancelled);
    }
    let zip = winhttp::download_bytes(&urls.zip_url, ZIP_MAX_BYTES, stop, on_progress)?;
    on_verifying();
    if !zip.sha256_hex.eq_ignore_ascii_case(&expected.zip_sha256) {
        logger::warn("更新压缩包 SHA-256 与 SHA256SUMS.txt 不一致，已中止且未解压");
        return Err(UpdateErrorKind::ChecksumMismatch);
    }

    let tag = version.tag();
    let zip_path = dir.path().join(format!("EdgeWave-{tag}-windows-x64.zip"));
    let sums_path = dir.path().join("SHA256SUMS.txt");
    fs::write(&zip_path, &zip.bytes).map_err(|_| UpdateErrorKind::ExtractFailed)?;
    fs::write(&sums_path, sums_text.as_bytes())
        .map_err(|_| UpdateErrorKind::ExtractFailed)?;
    Ok(StagedUpdate {
        dir,
        zip_path,
        sums_path,
        expected,
    })
}
