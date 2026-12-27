//! 真实目录弹出层导航栈（纯逻辑：零 `unsafe`、零 `windows::`）。
//!
//! 维护目录钻取层级、每层滚动位置恢复，以及深度上限与重复路径归一化防环。

/// 目录钻取最大深度（含根目录，防止符号链接环路或过深层级）。
pub const MAX_POPOVER_NAV_DEPTH: usize = 16;

/// 弹出层单层目录导航帧。
#[derive(Debug, Clone, PartialEq)]
pub struct PopoverNavFrame {
    pub name: String,
    pub path: String,
    pub saved_scroll: f32,
}

/// 弹出层目录导航栈（根目录深度为 1，钻入子目录后深度 >= 2）。
#[derive(Debug, Clone, Default)]
pub struct PopoverNavStack {
    frames: Vec<PopoverNavFrame>,
}

impl PopoverNavStack {
    pub fn new() -> Self {
        Self { frames: Vec::new() }
    }

    /// 重置为根目录单一帧（`saved_scroll = 0.0`）；若根路径为空则清空。
    pub fn reset(&mut self, root_name: String, root_path: String) {
        self.frames.clear();
        let trimmed_path = root_path.trim();
        if trimmed_path.is_empty() {
            return;
        }
        let name = resolve_display_name(&root_name, trimmed_path);
        self.frames.push(PopoverNavFrame {
            name,
            path: trimmed_path.to_string(),
            saved_scroll: 0.0,
        });
    }

    /// 清空导航栈。
    pub fn clear(&mut self) {
        self.frames.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// 当前帧数（空为 0，根目录为 1，子目录 >= 2）。
    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    /// 是否存在上级目录可返回。
    pub fn can_go_back(&self) -> bool {
        self.depth() > 1
    }

    pub fn current_path(&self) -> Option<&str> {
        self.frames.last().map(|frame| frame.path.as_str())
    }

    pub fn current_title(&self) -> Option<&str> {
        self.frames.last().map(|frame| frame.name.as_str())
    }

    /// 钻入子目录：保存当前栈顶滚动位置，并压入新帧。
    ///
    /// 拒绝空路径、已达 `MAX_POPOVER_NAV_DEPTH` 上限，或与当前栈顶归一化等价的路径。
    pub fn push(&mut self, name: String, path: String, current_scroll: f32) -> bool {
        let trimmed_path = path.trim();
        if trimmed_path.is_empty() || self.frames.len() >= MAX_POPOVER_NAV_DEPTH {
            return false;
        }
        let next_key = normalize_nav_path(trimmed_path);
        if self
            .frames
            .last()
            .is_some_and(|top| normalize_nav_path(&top.path) == next_key)
        {
            return false;
        }

        let scroll = if current_scroll.is_finite() {
            current_scroll.max(0.0)
        } else {
            0.0
        };
        if let Some(top) = self.frames.last_mut() {
            top.saved_scroll = scroll;
        }

        let resolved_name = resolve_display_name(&name, trimmed_path);
        self.frames.push(PopoverNavFrame {
            name: resolved_name,
            path: trimmed_path.to_string(),
            saved_scroll: 0.0,
        });
        true
    }

    /// 返回上级目录（仅在 `depth() > 1` 时生效），并返回新栈顶记录的 `saved_scroll`。
    pub fn pop(&mut self) -> Option<f32> {
        if self.frames.len() <= 1 {
            return None;
        }
        self.frames.pop();
        self.frames.last().map(|top| top.saved_scroll)
    }

    /// 原位更新根帧展示名称（重命名真实目录常用文件夹时同步面包屑与返回标题）。
    pub fn rename_root(&mut self, new_name: &str) {
        let trimmed = new_name.trim();
        if !trimmed.is_empty() {
            if let Some(root) = self.frames.first_mut() {
                root.name = trimmed.to_string();
            }
        }
    }

    /// 钻入子目录（`depth() >= 2`）时返回父级路径面包屑（如 `"文档 › 项目"`）。
    pub fn parent_breadcrumb(&self) -> Option<String> {
        if self.frames.len() < 2 {
            return None;
        }
        let mut out = String::new();
        for (i, frame) in self.frames[..self.frames.len() - 1].iter().enumerate() {
            if i > 0 {
                out.push_str(" › ");
            }
            out.push_str(&frame.name);
        }
        Some(out)
    }
}

fn normalize_nav_path(raw: &str) -> String {
    let mut normalized = raw.trim().replace('/', "\\");
    while normalized.ends_with('\\') {
        let bytes = normalized.as_bytes();
        let is_drive_root =
            bytes.len() == 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
        if is_drive_root || bytes.len() == 1 {
            break;
        }
        normalized.pop();
    }
    normalized.to_ascii_lowercase()
}

fn resolve_display_name(raw_name: &str, path: &str) -> String {
    let trimmed_name = raw_name.trim();
    if !trimmed_name.is_empty() {
        return trimmed_name.to_string();
    }
    let stripped = path.trim().trim_end_matches(['\\', '/']);
    if let Some(last) = stripped.rsplit(['\\', '/']).next().filter(|s| !s.is_empty()) {
        let bytes = last.as_bytes();
        if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            format!("{last}\\")
        } else {
            last.to_string()
        }
    } else {
        path.trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_and_clear_manage_root_frame_cleanly() {
        let mut stack = PopoverNavStack::new();
        assert!(stack.is_empty());
        assert_eq!(stack.depth(), 0);
        assert!(!stack.can_go_back());
        assert_eq!(stack.current_path(), None);
        assert_eq!(stack.current_title(), None);
        assert_eq!(stack.pop(), None);

        stack.reset("Docs".to_string(), r"C:\Users\Me\Docs".to_string());
        assert!(!stack.is_empty());
        assert_eq!(stack.depth(), 1);
        assert!(!stack.can_go_back());
        assert_eq!(stack.current_title(), Some("Docs"));
        assert_eq!(stack.current_path(), Some(r"C:\Users\Me\Docs"));
        assert_eq!(stack.pop(), None);

        stack.clear();
        assert!(stack.is_empty());
        assert_eq!(stack.depth(), 0);
        assert_eq!(stack.current_path(), None);
    }

    #[test]
    fn multi_level_push_and_pop_restore_saved_scroll_positions() {
        let mut stack = PopoverNavStack::new();
        stack.reset("Root".to_string(), r"C:\Root".to_string());

        assert!(stack.push("Level1".to_string(), r"C:\Root\Level1".to_string(), 84.5));
        assert_eq!(stack.depth(), 2);
        assert!(stack.can_go_back());
        assert_eq!(stack.current_title(), Some("Level1"));
        assert_eq!(stack.current_path(), Some(r"C:\Root\Level1"));

        // 空名称时自动使用路径末段兜底
        assert!(stack.push("   ".to_string(), r"C:\Root\Level1\DeepDir\".to_string(), 210.0));
        assert_eq!(stack.depth(), 3);
        assert_eq!(stack.current_title(), Some("DeepDir"));
        assert_eq!(stack.current_path(), Some(r"C:\Root\Level1\DeepDir\"));

        assert_eq!(stack.pop(), Some(210.0));
        assert_eq!(stack.depth(), 2);
        assert_eq!(stack.current_title(), Some("Level1"));
        assert_eq!(stack.current_path(), Some(r"C:\Root\Level1"));

        assert_eq!(stack.pop(), Some(84.5));
        assert_eq!(stack.depth(), 1);
        assert!(!stack.can_go_back());
        assert_eq!(stack.current_title(), Some("Root"));
        assert_eq!(stack.current_path(), Some(r"C:\Root"));

        // 根目录再次 pop 返回 None
        assert_eq!(stack.pop(), None);
        assert_eq!(stack.depth(), 1);
    }

    #[test]
    fn duplicate_paths_and_drive_root_normalization_are_rejected() {
        let mut stack = PopoverNavStack::new();
        stack.reset("C 盘".to_string(), r"C:\".to_string());

        // 盘符根大小写、正反斜杠与重复尾斜杠均判为同路径并拒绝
        assert!(!stack.push("C".to_string(), "c:/".to_string(), 10.0));
        assert!(!stack.push("C".to_string(), r"  C:\\\  ".to_string(), 10.0));
        assert!(!stack.push("Empty".to_string(), "   ".to_string(), 10.0));
        assert_eq!(stack.depth(), 1);

        // 进入子目录后，等价写法同样拒绝且不覆盖当前滚动记录
        assert!(stack.push("Work".to_string(), r"C:\Work".to_string(), 42.0));
        assert!(!stack.push("work".to_string(), "c:/work/".to_string(), 99.0));
        assert!(!stack.push("WORK".to_string(), r"C:\WORK\\".to_string(), 99.0));
        assert_eq!(stack.depth(), 2);

        // 盘符根空名兜底保留盘符根形态
        let mut root_fallback = PopoverNavStack::new();
        root_fallback.reset(String::new(), r"D:\".to_string());
        assert_eq!(root_fallback.current_title(), Some(r"D:\"));
    }

    #[test]
    fn push_enforces_max_popover_nav_depth_limit() {
        let mut stack = PopoverNavStack::new();
        stack.reset("L0".to_string(), r"C:\L0".to_string());
        let mut cur = r"C:\L0".to_string();
        for level in 1..MAX_POPOVER_NAV_DEPTH {
            cur.push_str(&format!(r"\L{level}"));
            assert!(
                stack.push(format!("L{level}"), cur.clone(), level as f32 * 10.0),
                "depth {level} should succeed"
            );
        }
        assert_eq!(stack.depth(), MAX_POPOVER_NAV_DEPTH);

        // 超过上限时拒绝压栈，并保持当前栈顶不变
        let overflow_path = format!(r"{cur}\Overflow");
        assert!(!stack.push("Overflow".to_string(), overflow_path, 999.0));
        assert_eq!(stack.depth(), MAX_POPOVER_NAV_DEPTH);
        assert_eq!(stack.current_title(), Some("L15"));
        assert_eq!(stack.pop(), Some((MAX_POPOVER_NAV_DEPTH - 1) as f32 * 10.0));
    }

    #[test]
    fn rename_root_and_parent_breadcrumb_work_across_depths() {
        let mut stack = PopoverNavStack::new();
        assert_eq!(stack.parent_breadcrumb(), None);
        stack.rename_root("Ignored");
        assert!(stack.is_empty());

        stack.reset("文档".to_string(), r"C:\Docs".to_string());
        assert_eq!(stack.parent_breadcrumb(), None);
        stack.rename_root("   ");
        assert_eq!(stack.current_title(), Some("文档"));

        assert!(stack.push("项目".to_string(), r"C:\Docs\Proj".to_string(), 10.0));
        assert_eq!(stack.parent_breadcrumb().as_deref(), Some("文档"));
        stack.rename_root(" 工作文档 ");
        assert_eq!(stack.parent_breadcrumb().as_deref(), Some("工作文档"));

        assert!(stack.push("源码".to_string(), r"C:\Docs\Proj\Src".to_string(), 20.0));
        assert_eq!(stack.parent_breadcrumb().as_deref(), Some("工作文档 › 项目"));
        assert_eq!(stack.current_title(), Some("源码"));
    }
}
