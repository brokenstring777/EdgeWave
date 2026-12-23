//! 配置层“锚点式”安全重排方法（纯逻辑、零 `unsafe`，避免 `ops.rs` 膨胀）。

use super::folders::folder_config_id;
use super::schema::AppConfig;
use crate::core::drag_reorder::reorder_vec_relative;

impl AppConfig {
    /// 将 `favorites.apps` 中的 `source_name` 移至 `before_name` 之前（`None` 表示移至末尾），大小写无关匹配。
    /// 采用“锚点邻居名”而非裸下标，确保夹杂已隐藏或暂未扫描到的应用时不发生错位或丢项。
    pub fn reorder_favorite_relative(
        &mut self,
        source_name: &str,
        before_name: Option<&str>,
    ) -> bool {
        let src = source_name.trim();
        if src.is_empty() {
            return false;
        }
        let before = before_name.map(str::trim);
        if matches!(before, Some("")) {
            return false;
        }
        if let Some(b) = before {
            if b.eq_ignore_ascii_case(src) {
                return false;
            }
        }
        reorder_vec_relative(
            &mut self.favorites.apps,
            |item| item.trim().eq_ignore_ascii_case(src),
            before.map(|b| move |item: &String| item.trim().eq_ignore_ascii_case(b)),
        )
    }

    /// 将 `source_id` 对应的文件夹/分组移至 `before_id` 之前（`None` 表示移至末尾）。
    pub fn reorder_folder_by_id(&mut self, source_id: &str, before_id: Option<&str>) -> bool {
        let src = source_id.trim();
        if src.is_empty() {
            return false;
        }
        let before = before_id.map(str::trim);
        if matches!(before, Some("")) {
            return false;
        }
        if let Some(b) = before {
            if b == src {
                return false;
            }
        }
        reorder_vec_relative(
            &mut self.folders,
            |f| folder_config_id(f) == src,
            before.map(|b| move |f: &super::schema::FolderConfig| folder_config_id(f) == b),
        )
    }

    /// 仅对 `kind == "app_group"` 生效：将成员 `source_name` 移至 `before_name` 之前（`None` 移至末尾）。
    /// 对真实磁盘目录（`directory`）永远返回 `false`。
    pub fn reorder_app_group_member_relative(
        &mut self,
        group_id: &str,
        source_name: &str,
        before_name: Option<&str>,
    ) -> bool {
        let src = source_name.trim();
        if src.is_empty() {
            return false;
        }
        let before = before_name.map(str::trim);
        if matches!(before, Some("")) {
            return false;
        }
        if let Some(b) = before {
            if b.eq_ignore_ascii_case(src) {
                return false;
            }
        }
        let Some(folder) = self.folders.iter_mut().find(|f| {
            f.kind.eq_ignore_ascii_case("app_group") && folder_config_id(f) == group_id
        }) else {
            return false;
        };
        reorder_vec_relative(
            &mut folder.app_names,
            |item| item.trim().eq_ignore_ascii_case(src),
            before.map(|b| move |item: &String| item.trim().eq_ignore_ascii_case(b)),
        )
    }

    /// 键盘后备相邻步进：仅对 `kind == "app_group"` 生效，将成员向上/向下挪一位；真实目录永远返回 `false`。
    #[allow(dead_code)]
    pub fn move_app_group_member_step(
        &mut self,
        group_id: &str,
        app_name: &str,
        delta: isize,
    ) -> bool {
        if delta == 0 {
            return false;
        }
        let needle = app_name.trim();
        if needle.is_empty() {
            return false;
        }
        let Some(folder) = self.folders.iter_mut().find(|f| {
            f.kind.eq_ignore_ascii_case("app_group") && folder_config_id(f) == group_id
        }) else {
            return false;
        };
        let Some(pos) = folder
            .app_names
            .iter()
            .position(|a| a.trim().eq_ignore_ascii_case(needle))
        else {
            return false;
        };
        let target = pos as isize + delta;
        if target < 0 || (target as usize) >= folder.app_names.len() {
            return false;
        }
        folder.app_names.swap(pos, target as usize);
        true
    }
}
