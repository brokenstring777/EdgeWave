//! 有限拖拽排序纯逻辑状态机与锚点重排辅助（零 `unsafe`、零 `windows::`）。

/// 启动拖拽的死区阈值（DIP）：相对按下点移动距离达到或超过该值时，由 `Pending` 晋升为 `Active`。
pub const DRAG_START_THRESHOLD_DIP: f32 = 8.0;

/// 允许拖拽重排的三个隔离作用域（严禁跨区拖拽，严禁真实目录弹出层）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DragZone {
    Favorites,
    Folders,
    AppGroupItems { group_id: String },
}

/// 按下后但尚未超过死区的拖拽候选。
#[derive(Debug, Clone, PartialEq)]
pub struct DragCandidate {
    pub zone: DragZone,
    pub source_index: usize,
    pub source_id: String,
    pub origin_dip: (f32, f32),
}

/// 已超过死区、正在进行的拖拽会话。
#[derive(Debug, Clone, PartialEq)]
pub struct DragActive {
    pub zone: DragZone,
    pub source_index: usize,
    pub source_id: String,
    pub origin_dip: (f32, f32),
    pub cursor_y_dip: f32,
    pub insert_before: usize,
    pub indicator_y_dip: f32,
    pub row_count: usize,
}

impl DragActive {
    pub fn is_effective_move(&self) -> bool {
        is_effective_move(self.source_index, self.insert_before)
    }

    pub fn is_source_row(&self, zone: &DragZone, row_id: &str) -> bool {
        &self.zone == zone && self.source_id == row_id
    }
}

/// 有限拖拽会话状态机。
#[derive(Debug, Clone, Default, PartialEq)]
pub enum DragSession {
    #[default]
    Idle,
    Pending(DragCandidate),
    Active(DragActive),
}

impl DragSession {
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Active(_))
    }

    #[cfg(test)]
    pub fn is_pending(&self) -> bool {
        matches!(self, Self::Pending(_))
    }

    pub fn active(&self) -> Option<&DragActive> {
        match self {
            Self::Active(a) => Some(a),
            _ => None,
        }
    }

    /// 彻底归零拖拽状态；返回此前是否非 `Idle`。
    pub fn clear(&mut self) -> bool {
        let was_busy = !matches!(self, Self::Idle);
        *self = Self::Idle;
        was_busy
    }

    /// 仅在处于 `Active` 状态时取消并归零；返回是否取消了活跃拖拽。
    pub fn cancel_active(&mut self) -> bool {
        if self.is_active() {
            *self = Self::Idle;
            true
        } else {
            false
        }
    }

    /// 判断指针相对按下点是否已达到启动拖拽死区（`>= DRAG_START_THRESHOLD_DIP`）。
    pub fn exceeds_threshold(origin_dip: (f32, f32), cursor_dip: (f32, f32)) -> bool {
        let dx = cursor_dip.0 - origin_dip.0;
        let dy = cursor_dip.1 - origin_dip.1;
        dx.hypot(dy) >= DRAG_START_THRESHOLD_DIP
    }
}

/// 拖拽或键盘重排提交后的锚点式命令（由宿主层负责原子落盘与内存原位更新）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReorderCommand {
    Favorite {
        source_name: String,
        before_name: Option<String>,
        source_id: Option<String>,
        before_id: Option<String>,
    },
    Folder {
        source_id: String,
        before_id: Option<String>,
    },
    AppGroupMember {
        group_id: String,
        source_name: String,
        before_name: Option<String>,
        source_index: Option<usize>,
        before_index: Option<usize>,
    },
}

/// 判定插入缝隙相对源位置是否构成有效移动（拖回原位或紧邻自己前后都算无变化）。
pub fn is_effective_move(source_index: usize, insert_before: usize) -> bool {
    insert_before != source_index && insert_before != source_index + 1
}

/// 禁止跨区域拖拽：仅当目标所在域与源域完全一致时才允许交互。
#[cfg(test)]
pub fn is_same_drag_zone(source_zone: &DragZone, target_zone: Option<&DragZone>) -> bool {
    target_zone == Some(source_zone)
}

/// 根据同域各行 `(y, h)` 与光标 `cursor_y` 计算插入缝隙下标（`0..=row_count`）与横线中心 `indicator_y_dip`。
pub fn compute_insertion_slot(row_rects: &[(f32, f32)], cursor_y: f32) -> (usize, f32) {
    if row_rects.is_empty() {
        return (0, cursor_y);
    }
    for (idx, &(y, h)) in row_rects.iter().enumerate() {
        let midpoint = y + h * 0.5;
        if cursor_y < midpoint {
            let indicator_y = if idx == 0 {
                y
            } else {
                let (prev_y, prev_h) = row_rects[idx - 1];
                ((prev_y + prev_h) + y) * 0.5
            };
            return (idx, indicator_y);
        }
    }
    let (last_y, last_h) = row_rects[row_rects.len() - 1];
    (row_rects.len(), last_y + last_h)
}

/// 基于原始可见键序列与 `insert_before` 生成锚点式 `ReorderCommand`（无有效移动时返回 `None`）。
pub fn build_reorder_command(
    zone: &DragZone,
    ordered_keys: &[String],
    source_index: usize,
    insert_before: usize,
) -> Option<ReorderCommand> {
    if source_index >= ordered_keys.len()
        || insert_before > ordered_keys.len()
        || !is_effective_move(source_index, insert_before)
    {
        return None;
    }
    let source_key = ordered_keys[source_index].clone();
    let before_key = ordered_keys.get(insert_before).cloned();
    Some(match zone {
        DragZone::Favorites => ReorderCommand::Favorite {
            source_name: source_key,
            before_name: before_key,
            source_id: None,
            before_id: None,
        },
        DragZone::Folders => ReorderCommand::Folder {
            source_id: source_key,
            before_id: before_key,
        },
        DragZone::AppGroupItems { group_id } => ReorderCommand::AppGroupMember {
            group_id: group_id.clone(),
            source_name: source_key,
            before_name: before_key,
            source_index: Some(source_index),
            before_index: (insert_before < ordered_keys.len()).then_some(insert_before),
        },
    })
}

/// 锚点式原位重排辅助：将匹配 `source_match` 的元素移至匹配 `before_match` 的元素之前
/// （`has_before = false` 表示移至末尾），保留所有未参与重排的隐藏/缺失元素原相对位置不丢失。
pub fn reorder_vec_relative<T>(
    items: &mut Vec<T>,
    source_match: impl Fn(&T) -> bool,
    before_match: Option<impl Fn(&T) -> bool>,
) -> bool {
    let Some(src_pos) = items.iter().position(&source_match) else {
        return false;
    };
    let insert_pos = match before_match {
        None => {
            if src_pos + 1 >= items.len() {
                return false;
            }
            items.len() - 1
        }
        Some(match_before) => {
            let Some(before_pos) = items.iter().position(match_before) else {
                return false;
            };
            if before_pos == src_pos {
                return false;
            }
            if before_pos > src_pos {
                before_pos - 1
            } else {
                before_pos
            }
        }
    };
    if insert_pos == src_pos {
        return false;
    }
    let item = items.remove(src_pos);
    items.insert(insert_pos, item);
    true
}

#[cfg(test)]
mod tests;
