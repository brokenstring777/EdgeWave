use super::apply::{
    cleanup_update_leftovers, copy_files_to_dest_dir, fallback_updates_dir, probe_dir_writable,
    replace_executable_file, sibling_binary_path,
};
use super::*;
use crate::core::updater::{
    classify_install_dir, FallbackReason, SemVer, UpdateApplyMode, UpdateErrorKind,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(tag: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "edgewave_updater_test_{tag}_{}_{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("创建更新测试临时目录失败");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn setup_exe(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let exe = dir.join("EdgeWave.exe");
    let new_path = sibling_binary_path(&exe, ".new");
    let old_path = sibling_binary_path(&exe, ".old");
    fs::write(&exe, b"OLD-EXE-BYTE-BODY").expect("写入旧 exe");
    (exe, new_path, old_path)
}

#[test]
fn atomic_replace_renames_old_installs_new_and_cleanup_removes_old() {
    let tmp = TempDirGuard::new("atomic_ok");
    let (exe, new_path, old_path) = setup_exe(tmp.path());
    // 预置一个陈旧 .old，验证替换前最佳努力删除旧残留。
    fs::write(&old_path, b"STALE-OLD").expect("写入陈旧 old");

    let mut launched: Option<PathBuf> = None;
    let res = replace_executable_file(
        &exe,
        &new_path,
        &old_path,
        b"NEW-EXE-BYTE-BODY",
        |launched_exe, launched_dir| {
            assert_eq!(launched_dir, tmp.path());
            launched = Some(launched_exe.to_path_buf());
            Ok(())
        },
    );
    assert_eq!(res, Ok(()));
    assert_eq!(launched.as_deref(), Some(exe.as_path()));
    assert_eq!(fs::read(&exe).unwrap(), b"NEW-EXE-BYTE-BODY");
    assert_eq!(fs::read(&old_path).unwrap(), b"OLD-EXE-BYTE-BODY");
    assert!(!new_path.exists());

    // cleanup_old_binary 等价清理：仅移除 .old/.new，保留当前 exe。
    assert!(cleanup_update_leftovers(&exe));
    assert!(!old_path.exists());
    assert!(!new_path.exists());
    assert_eq!(fs::read(&exe).unwrap(), b"NEW-EXE-BYTE-BODY");
    // 无残留时再次调用保持幂等。
    assert!(cleanup_update_leftovers(&exe));
}

#[test]
fn atomic_replace_rolls_back_when_new_process_launch_fails() {
    let tmp = TempDirGuard::new("launch_fail_rollback");
    let (exe, new_path, old_path) = setup_exe(tmp.path());

    let res = replace_executable_file(
        &exe,
        &new_path,
        &old_path,
        b"BROKEN-NEW-EXE",
        |_exe, _dir| Err(UpdateErrorKind::ReplaceFailed),
    );
    assert_eq!(res, Err(UpdateErrorKind::ReplaceFailed));
    // 原 exe 完整恢复，.old/.new 不残留。
    assert_eq!(fs::read(&exe).unwrap(), b"OLD-EXE-BYTE-BODY");
    assert!(!old_path.exists());
    assert!(!new_path.exists());
    assert!(cleanup_update_leftovers(&exe));
}

#[test]
fn atomic_replace_leaves_current_exe_untouched_when_new_write_fails() {
    let tmp = TempDirGuard::new("write_fail");
    let (exe, _new_path, old_path) = setup_exe(tmp.path());
    // 指向不存在目录的 .new 路径 → File::create 失败，当前 exe 必须原样保留。
    let bad_new = tmp.path().join("missing_subdir").join("EdgeWave.exe.new");

    let res = replace_executable_file(&exe, &bad_new, &old_path, b"x", |_e, _d| Ok(()));
    assert_eq!(res, Err(UpdateErrorKind::ReplaceFailed));
    assert_eq!(fs::read(&exe).unwrap(), b"OLD-EXE-BYTE-BODY");
    assert!(!old_path.exists());
}

#[test]
fn writable_probe_returns_true_and_leaves_no_probe_file() {
    let tmp = TempDirGuard::new("probe_ok");
    assert!(probe_dir_writable(tmp.path()));
    let entries: Vec<_> = fs::read_dir(tmp.path())
        .expect("读取临时目录")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name())
        .collect();
    assert!(
        entries.is_empty(),
        "probe 文件不得残留: {entries:?}"
    );
    // 不存在的目录返回 false，且不会凭空创建残留文件。
    let missing = tmp.path().join("does_not_exist");
    assert!(!probe_dir_writable(&missing));
    assert!(!missing.exists());
}

#[test]
fn fallback_copy_writes_verified_package_into_downloads_or_local_fallback() {
    let tmp = TempDirGuard::new("fallback_copy");
    let staging = tmp.path().join("staging");
    fs::create_dir_all(&staging).unwrap();
    let zip_src = staging.join("EdgeWave-v1.8.0-windows-x64.zip");
    let sums_src = staging.join("SHA256SUMS.txt");
    fs::write(&zip_src, b"ZIP-CONTENT-FOR-TEST").unwrap();
    fs::write(&sums_src, b"abc  EdgeWave-v1.8.0-windows-x64.zip\n").unwrap();
    let ver = SemVer::new(1, 8, 0);

    // 优先 Downloads 目录：直接写入该目录，文件名规范。
    let downloads = tmp.path().join("Downloads");
    let dest = fallback_updates_dir(Some(&downloads), None, ver);
    assert_eq!(dest, downloads);
    let zip_dest = copy_files_to_dest_dir(&zip_src, &sums_src, &dest, ver).expect("复制到下载目录");
    assert_eq!(zip_dest, downloads.join("EdgeWave-v1.8.0-windows-x64.zip"));
    assert_eq!(fs::read(&zip_dest).unwrap(), b"ZIP-CONTENT-FOR-TEST");
    assert_eq!(
        fs::read(downloads.join("SHA256SUMS.txt")).unwrap(),
        b"abc  EdgeWave-v1.8.0-windows-x64.zip\n"
    );

    // Downloads 不可用时回退 %LOCALAPPDATA%\EdgeWave\updates\v{v}。
    let local = tmp.path().join("LocalAppData");
    let fallback_dest = fallback_updates_dir(None, Some(&local), ver);
    assert_eq!(
        fallback_dest,
        local.join("EdgeWave").join("updates").join("v1.8.0")
    );
    let fallback_zip =
        copy_files_to_dest_dir(&zip_src, &sums_src, &fallback_dest, ver).expect("复制到回退目录");
    assert!(fallback_zip.is_file());
    assert!(fallback_dest.join("SHA256SUMS.txt").is_file());

    // 源文件缺失时复制失败且返回 ReplaceFailed。
    let missing_src = staging.join("missing.zip");
    assert_eq!(
        copy_files_to_dest_dir(&missing_src, &sums_src, &fallback_dest, ver),
        Err(UpdateErrorKind::ReplaceFailed)
    );
}

#[test]
fn readonly_and_package_manager_paths_route_to_fallback_modes() {
    let ver = SemVer::new(1, 8, 0);
    // 只读普通目录 → ReadOnlyDir 降级；包管理器路径优先 → PackageManager 降级。
    assert_eq!(
        classify_install_dir(r"C:\Tools\EdgeWave\EdgeWave.exe", false),
        UpdateApplyMode::Fallback(FallbackReason::ReadOnlyDir)
    );
    assert_eq!(
        classify_install_dir(r"C:\Users\Alice\scoop\apps\edgewave\current\EdgeWave.exe", true),
        UpdateApplyMode::Fallback(FallbackReason::PackageManager)
    );
    assert_eq!(
        classify_install_dir(r"C:\Users\Alice\AppData\Local\Microsoft\WinGet\Packages\x\EdgeWave.exe", true),
        UpdateApplyMode::Fallback(FallbackReason::PackageManager)
    );
    assert_eq!(
        classify_install_dir(r"C:\Program Files\WindowsApps\EdgeWave\x\EdgeWave.exe", true),
        UpdateApplyMode::Fallback(FallbackReason::PackageManager)
    );
    // 回退目录解析对任意降级原因一致，均落到 Downloads 或 LocalAppData 子目录。
    let tmp = TempDirGuard::new("fallback_dir_route");
    assert_eq!(
        fallback_updates_dir(Some(&tmp.path().join("Dl")), Some(tmp.path()), ver),
        tmp.path().join("Dl")
    );
    assert_eq!(
        fallback_updates_dir(None, Some(tmp.path()), ver),
        tmp.path().join("EdgeWave").join("updates").join("v1.8.0")
    );
}

#[test]
fn updater_handle_is_lazy_and_cold_handle_creates_no_thread() {
    let mut handle = UpdaterHandle::new();
    assert!(!handle.is_busy());
    // 关闭未启动线程的句柄必须安全且立即返回（bounded wait 不阻塞）。
    handle.shutdown();
    assert!(!handle.is_busy());
}
