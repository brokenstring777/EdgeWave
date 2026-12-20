use crate::core::folder_reader;
use crate::core::icon_normalize::decode_png_to_premul_bgra;
use crate::core::logger;
use crate::core::model::{AppEvent, DecodedIcon, WorkerTask};
use crate::platform::app_scanner;
use crate::platform::icon_cache::{extract_or_load_icon, IconCacheStats};
use crate::platform::wallpaper;
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// 常驻后台 STA COM 工作线程：处理应用扫描、目录读取、图标预解码与壁纸亮度采样。
pub struct StaWorker {
    tx: Sender<WorkerTask>,
    join: Option<JoinHandle<()>>,
}

impl StaWorker {
    pub fn spawn(hwnd_raw: isize, wake_msg: u32, event_tx: Sender<AppEvent>) -> Self {
        let (tx, rx) = mpsc::channel::<WorkerTask>();
        let join = thread::spawn(move || {
            // SAFETY: 为后台工作线程初始化独立 STA COM 套间，退出前配对反初始化。
            let com_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
            if !com_ok {
                logger::error("后台 STA 工作线程 CoInitializeEx 失败");
            }

            while let Ok(task) = rx.recv() {
                match task {
                    WorkerTask::ScanApps(cfg) => {
                        let snap = app_scanner::scan_apps_in_current_sta(&cfg);
                        let _ = event_tx.send(AppEvent::SnapshotReady(snap));
                        wake_ui(hwnd_raw, wake_msg);
                    }
                    WorkerTask::ReadFolder {
                        folder_id,
                        path,
                        max_items,
                        icon_style,
                    } => {
                        let mut items =
                            folder_reader::read_directory_items(Path::new(&path), max_items);
                        let mut stats = IconCacheStats::default();
                        let mut predecoded_icons = HashMap::new();
                        for item in &mut items {
                            item.icon_path =
                                extract_or_load_icon(&item.path, icon_style, &mut stats);
                            if let Some(ref p) = item.icon_path {
                                if !predecoded_icons.contains_key(p) {
                                    if let Ok((width, height, premul_bgra)) =
                                        decode_png_to_premul_bgra(Path::new(p))
                                    {
                                        predecoded_icons.insert(
                                            p.clone(),
                                            DecodedIcon {
                                                width,
                                                height,
                                                premul_bgra,
                                            },
                                        );
                                    }
                                }
                            }
                        }
                        let _ = event_tx.send(AppEvent::FolderItemsReady {
                            folder_id,
                            items,
                            predecoded_icons,
                        });
                        wake_ui(hwnd_raw, wake_msg);
                    }
                    WorkerTask::SampleWallpaper {
                        is_right,
                        prev_is_light,
                    } => {
                        let sample = wallpaper::sample_auto_theme_in_sta(is_right, prev_is_light);
                        let _ = event_tx.send(AppEvent::WallpaperThemeReady {
                            is_light: sample.is_light,
                            luminance: sample.luminance,
                            accent_rgb: sample.accent_rgb,
                            is_dynamic: sample.is_dynamic,
                            source: sample.source,
                        });
                        wake_ui(hwnd_raw, wake_msg);
                    }
                    WorkerTask::Shutdown => break,
                }
            }

            if com_ok {
                // SAFETY: 与本线程的 CoInitializeEx 成对调用。
                unsafe {
                    CoUninitialize();
                }
            }
        });

        Self {
            tx,
            join: Some(join),
        }
    }

    pub fn send(&self, task: WorkerTask) {
        let _ = self.tx.send(task);
    }
}

impl Drop for StaWorker {
    fn drop(&mut self) {
        let _ = self.tx.send(WorkerTask::Shutdown);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

fn wake_ui(hwnd_raw: isize, wake_msg: u32) {
    // SAFETY: 向主 UI 线程投递无数据轻量唤醒消息。
    unsafe {
        let _ = PostMessageW(HWND(hwnd_raw as *mut _), wake_msg, WPARAM(0), LPARAM(0));
    }
}
