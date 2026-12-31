//! 更新应用层：暂存目录托管、下载校验、只读/包管理器降级、`tar.exe` 解压二次核验、
//! 同卷原子热替换与失败回滚、拉起带 `--wait-pid` 的新进程。

use crate::core::logger;
use crate::core::updater::{
    classify_install_dir, SemVer, Sha256, UpdateApplyMode, UpdateErrorKind, UpdateStatus,
    MAX_EXE_BYTES, MIN_EXE_BYTES,
};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::Shell::{SHGetKnownFolderPath, FOLDERID_Downloads, KF_FLAG_DEFAULT};

mod stage;
pub use self::stage::{stage_and_verify, StagedUpdate};

const CREATE_NO_WINDOW_FLAG: u32 = 0x0800_0000;
const TAR_TIMEOUT: Duration = Duration::from_secs(30);
const TAR_POLL_INTERVAL: Duration = Duration::from_millis(40);

/// 以创建+写入+删除临时探针文件探测目录实际可写性；清理必须成功。
pub fn probe_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".edgewave_upd_probe_{}", std::process::id()));
    let wrote = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe)
        .and_then(|mut file| file.write_all(b"edgewave-probe"));
    let ok = wrote.is_ok();
    let removed = fs::remove_file(&probe).is_ok();
    ok && removed
}

/// 计算降级复制目录：优先用户 Downloads；缺失时回退 `%LOCALAPPDATA%\EdgeWave\updates\v{v}`。
pub fn fallback_updates_dir(
    downloads: Option<&Path>,
    local_appdata: Option<&Path>,
    version: SemVer,
) -> PathBuf {
    if let Some(dir) = downloads {
        return dir.to_path_buf();
    }
    let base = local_appdata
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    base.join("EdgeWave").join("updates").join(version.tag())
}

fn resolve_downloads_dir() -> Option<PathBuf> {
    // SAFETY: SHGetKnownFolderPath 返回的 PWSTR 通过 CoTaskMemFree 成对释放。
    unsafe {
        let pwstr =
            SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, HANDLE::default()).ok()?;
        let path = pwstr.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(pwstr.0.cast()));
        path.filter(|p| !p.as_os_str().is_empty())
    }
}

/// 将已校验的 ZIP 与 `SHA256SUMS.txt` 复制到目标目录，并复检目标文件存在。
pub fn copy_files_to_dest_dir(
    zip_src: &Path,
    sums_src: &Path,
    dest_dir: &Path,
    version: SemVer,
) -> Result<PathBuf, UpdateErrorKind> {
    fs::create_dir_all(dest_dir).map_err(|_| UpdateErrorKind::ReplaceFailed)?;
    let zip_dest = dest_dir.join(format!("EdgeWave-{}-windows-x64.zip", version.tag()));
    let sums_dest = dest_dir.join("SHA256SUMS.txt");
    fs::copy(zip_src, &zip_dest).map_err(|_| UpdateErrorKind::ReplaceFailed)?;
    fs::copy(sums_src, &sums_dest).map_err(|_| UpdateErrorKind::ReplaceFailed)?;
    if !zip_dest.is_file() || !sums_dest.is_file() {
        return Err(UpdateErrorKind::ReplaceFailed);
    }
    Ok(zip_dest)
}

/// 阶段 B/C 入口：判定安装目录资格；不可原地替换时自动降级复制，否则解压核验并热替换。
pub fn apply_staged(
    version: SemVer,
    staged: &StagedUpdate,
    stop: &AtomicBool,
) -> Result<UpdateStatus, UpdateErrorKind> {
    let current_exe = std::env::current_exe().map_err(|_| UpdateErrorKind::ReplaceFailed)?;
    let exe_dir = current_exe
        .parent()
        .ok_or(UpdateErrorKind::ReplaceFailed)?
        .to_path_buf();
    let writable = probe_dir_writable(&exe_dir);
    let exe_display = current_exe.to_string_lossy().to_string();
    match classify_install_dir(&exe_display, writable) {
        UpdateApplyMode::Fallback(reason) => {
            let downloads = resolve_downloads_dir();
            let local_appdata = std::env::var_os("LOCALAPPDATA")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from);
            let dest_dir = fallback_updates_dir(downloads.as_deref(), local_appdata.as_deref(), version);
            let zip_path = copy_files_to_dest_dir(&staged.zip_path, &staged.sums_path, &dest_dir, version)?;
            logger::info(&format!(
                "更新进入只读/包管理器降级路径: version={}, zip={}",
                version.tag(),
                logger::redact_path(&zip_path.to_string_lossy())
            ));
            Ok(UpdateStatus::FallbackDownloaded {
                version,
                zip_path: zip_path.to_string_lossy().to_string(),
                reason,
            })
        }
        UpdateApplyMode::InPlaceReplace => {
            let new_exe_bytes = extract_and_verify_exe(version, staged, stop)?;
            replace_and_restart(&current_exe, &exe_dir, &new_exe_bytes)?;
            Ok(UpdateStatus::Restarting { version })
        }
    }
}

/// 解析系统目录下绝对路径的 `tar.exe`（绝不走 PATH 检索）。
fn system_tar_path() -> Option<PathBuf> {
    let mut buf = [0u16; 260];
    // SAFETY: 固定栈缓冲区足够容纳系统目录；返回不含 NUL 的字符数。
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    let dir = String::from_utf16_lossy(&buf[..len]);
    let tar = Path::new(&dir).join("tar.exe");
    tar.is_file().then_some(tar)
}

fn extract_and_verify_exe(
    version: SemVer,
    staged: &StagedUpdate,
    stop: &AtomicBool,
) -> Result<Vec<u8>, UpdateErrorKind> {
    let extract_dir = staged.staging_path().join("extract");
    fs::create_dir_all(&extract_dir).map_err(|_| UpdateErrorKind::ExtractFailed)?;
    let tar = system_tar_path().ok_or(UpdateErrorKind::ExtractFailed)?;
    let mut child = Command::new(&tar)
        .arg("-xf")
        .arg(&staged.zip_path)
        .arg("-C")
        .arg(&extract_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW_FLAG)
        .spawn()
        .map_err(|_| UpdateErrorKind::ExtractFailed)?;

    let started = Instant::now();
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|_| UpdateErrorKind::ExtractFailed)?
        {
            break status;
        }
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(UpdateErrorKind::Cancelled);
        }
        if started.elapsed() > TAR_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(UpdateErrorKind::ExtractFailed);
        }
        std::thread::sleep(TAR_POLL_INTERVAL);
    };
    if !status.success() {
        return Err(UpdateErrorKind::ExtractFailed);
    }

    let pkg_dir = format!("EdgeWave-{}-windows-x64", version.tag());
    let new_exe = extract_dir.join(pkg_dir).join("EdgeWave.exe");
    let meta = fs::symlink_metadata(&new_exe).map_err(|_| UpdateErrorKind::ExtractFailed)?;
    let file_type = meta.file_type();
    if !file_type.is_file() || file_type.is_symlink() {
        return Err(UpdateErrorKind::ExtractFailed);
    }
    if !(MIN_EXE_BYTES..=MAX_EXE_BYTES).contains(&meta.len()) {
        return Err(UpdateErrorKind::ExtractFailed);
    }
    let bytes = fs::read(&new_exe).map_err(|_| UpdateErrorKind::ExtractFailed)?;
    if bytes.len() < 2 || &bytes[..2] != b"MZ" {
        return Err(UpdateErrorKind::ExtractFailed);
    }
    let actual = Sha256::digest_hex_lower(&bytes);
    if !actual.eq_ignore_ascii_case(&staged.expected.exe_sha256) {
        logger::warn("更新包内 EdgeWave.exe SHA-256 与期望不一致，已中止且未触碰当前程序");
        return Err(UpdateErrorKind::ChecksumMismatch);
    }
    Ok(bytes)
}

/// 同卷原子替换当前可执行文件，并在拉起新进程失败时完整回滚。
pub fn replace_and_restart(
    current_exe: &Path,
    exe_dir: &Path,
    new_bytes: &[u8],
) -> Result<(), UpdateErrorKind> {
    let exe_name = current_exe
        .file_name()
        .ok_or(UpdateErrorKind::ReplaceFailed)?
        .to_os_string();
    let new_path = exe_dir.join(sibling_name(&exe_name, ".new"));
    let old_path = exe_dir.join(sibling_name(&exe_name, ".old"));
    replace_executable_file(current_exe, &new_path, &old_path, new_bytes, |exe, dir| {
        spawn_waiter_process(exe, dir)
    })
}

fn sibling_name(name: &std::ffi::OsStr, suffix: &str) -> std::ffi::OsString {
    let mut out = name.to_os_string();
    out.push(suffix);
    out
}

/// 同目录 `EdgeWave.exe.old` / `.new` / 任意后缀兄弟路径构造。
pub(super) fn sibling_binary_path(exe: &Path, suffix: &str) -> PathBuf {
    match exe.file_name() {
        Some(name) => exe.with_file_name(sibling_name(name, suffix)),
        None => exe.to_path_buf(),
    }
}

/// 清理同目录残留 `EdgeWave.exe.old` 与 `EdgeWave.exe.new`；返回是否已无残留。
pub(super) fn cleanup_update_leftovers(exe: &Path) -> bool {
    let mut clean = true;
    for suffix in [".old", ".new"] {
        let path = sibling_binary_path(exe, suffix);
        if path.exists() {
            match fs::remove_file(&path) {
                Ok(()) => logger::info(&format!(
                    "已清理更新残留文件: {}",
                    logger::redact_path(&path.to_string_lossy())
                )),
                Err(_) => clean = false,
            }
        }
    }
    clean
}

/// 可测试的原子替换核心：写 `.new` 并 `sync_all` → 删除旧 `.old` → 运行中 exe 改名为
/// `.old` → `.new` 上位 → 调用 `launch` 拉起新进程；任一步失败按规格回滚。
pub(super) fn replace_executable_file<F>(
    current_exe: &Path,
    new_path: &Path,
    old_path: &Path,
    new_bytes: &[u8],
    launch: F,
) -> Result<(), UpdateErrorKind>
where
    F: FnOnce(&Path, &Path) -> Result<(), UpdateErrorKind>,
{
    let exe_dir = current_exe.parent().ok_or(UpdateErrorKind::ReplaceFailed)?;
    let mut file = File::create(new_path).map_err(|_| UpdateErrorKind::ReplaceFailed)?;
    if file.write_all(new_bytes).is_err() || file.sync_all().is_err() {
        drop(file);
        let _ = fs::remove_file(new_path);
        return Err(UpdateErrorKind::ReplaceFailed);
    }
    drop(file);

    let _ = fs::remove_file(old_path);
    fs::rename(current_exe, old_path).map_err(|_| {
        let _ = fs::remove_file(new_path);
        UpdateErrorKind::ReplaceFailed
    })?;
    if fs::rename(new_path, current_exe).is_err() {
        let _ = fs::rename(old_path, current_exe);
        let _ = fs::remove_file(new_path);
        logger::warn("更新替换 .new 上位失败，已回滚恢复原可执行文件");
        return Err(UpdateErrorKind::ReplaceFailed);
    }
    if launch(current_exe, exe_dir).is_err() {
        let moved_aside = fs::rename(current_exe, new_path).is_ok();
        let restored = fs::rename(old_path, current_exe).is_ok();
        if restored {
            let _ = fs::remove_file(new_path);
            logger::warn("拉起更新后新进程失败，已回滚恢复原可执行文件");
        } else {
            if moved_aside {
                let _ = fs::rename(new_path, current_exe);
            }
            logger::error("拉起更新后新进程失败且回滚恢复未成功");
        }
        return Err(UpdateErrorKind::ReplaceFailed);
    }
    Ok(())
}

/// 拉起新进程并传递 `--wait-pid <当前 PID>`，切断标准句柄继承避免阻塞。
pub(super) fn spawn_waiter_process(exe: &Path, exe_dir: &Path) -> Result<(), UpdateErrorKind> {
    Command::new(exe)
        .arg("--wait-pid")
        .arg(std::process::id().to_string())
        .current_dir(exe_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|_| UpdateErrorKind::ReplaceFailed)
}
