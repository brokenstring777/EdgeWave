//! 纯 Rust 单行文本编辑状态机（零 `unsafe` / 零 `windows::`）。
//! 供顶部玻璃胶囊搜索框与文件夹重命名框共用，维护 UTF-8 字符边界、
//! 全选状态与 IME 预编辑（preedit）文本。

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SingleLineEditor {
    text: String,
    caret: usize,
    select_all: bool,
    max_chars: usize,
    ime_preedit: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WordClass {
    Whitespace,
    AsciiWord,
    UnicodeWord,
    Punct,
}

fn classify_char(ch: char) -> WordClass {
    if ch.is_whitespace() {
        WordClass::Whitespace
    } else if ch.is_ascii_alphanumeric() || ch == '_' {
        WordClass::AsciiWord
    } else if ch.is_alphanumeric() {
        WordClass::UnicodeWord
    } else {
        WordClass::Punct
    }
}

fn floor_char_boundary(s: &str, idx: usize) -> usize {
    let mut pos = idx.min(s.len());
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

impl SingleLineEditor {
    pub fn new(max_chars: usize) -> Self {
        Self {
            text: String::new(),
            caret: 0,
            select_all: false,
            max_chars,
            ime_preedit: String::new(),
        }
    }

    pub fn with_text(initial: &str, max_chars: usize) -> Self {
        let text: String = initial.chars().take(max_chars).collect();
        let caret = text.len();
        Self {
            text,
            caret,
            select_all: false,
            max_chars,
            ime_preedit: String::new(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    #[allow(dead_code)]
    pub fn caret_byte(&self) -> usize {
        self.caret
    }

    pub fn is_select_all(&self) -> bool {
        self.select_all
    }

    #[allow(dead_code)]
    pub fn ime_preedit(&self) -> &str {
        &self.ime_preedit
    }

    pub fn is_empty_visual(&self) -> bool {
        self.text.is_empty() && self.ime_preedit.is_empty()
    }

    #[allow(dead_code)]
    pub fn set_text(&mut self, s: &str) {
        self.text = s.chars().take(self.max_chars).collect();
        self.caret = self.text.len();
        self.select_all = false;
        self.ime_preedit.clear();
    }

    pub fn clear(&mut self) -> bool {
        if self.text.is_empty() && !self.select_all && self.ime_preedit.is_empty() {
            return false;
        }
        self.text.clear();
        self.caret = 0;
        self.select_all = false;
        self.ime_preedit.clear();
        true
    }

    pub fn insert_char(&mut self, ch: char) -> bool {
        if ch.is_control() || self.max_chars == 0 {
            return false;
        }
        if self.select_all {
            self.text.clear();
            self.caret = 0;
            self.select_all = false;
        } else if self.text.chars().count() >= self.max_chars {
            return false;
        }
        self.text.insert(self.caret, ch);
        self.caret += ch.len_utf8();
        true
    }

    pub fn insert_str(&mut self, s: &str) -> bool {
        if self.max_chars == 0 {
            return false;
        }
        let filtered: Vec<char> = s
            .chars()
            .filter_map(|ch| {
                if ch == '\t' {
                    Some(' ')
                } else if ch.is_control() {
                    None
                } else {
                    Some(ch)
                }
            })
            .collect();
        if filtered.is_empty() {
            return false;
        }
        if self.select_all {
            self.text.clear();
            self.caret = 0;
            self.select_all = false;
        }
        let remain = self.max_chars.saturating_sub(self.text.chars().count());
        if remain == 0 {
            return false;
        }
        let chunk: String = filtered.into_iter().take(remain).collect();
        self.text.insert_str(self.caret, &chunk);
        self.caret += chunk.len();
        true
    }

    pub fn backspace(&mut self) -> bool {
        if self.select_all {
            self.text.clear();
            self.caret = 0;
            self.select_all = false;
            return true;
        }
        let Some((prev, _)) = self.text[..self.caret].char_indices().next_back() else {
            return false;
        };
        self.text.drain(prev..self.caret);
        self.caret = prev;
        true
    }

    pub fn delete_forward(&mut self) -> bool {
        if self.select_all {
            self.text.clear();
            self.caret = 0;
            self.select_all = false;
            return true;
        }
        let Some(ch) = self.text[self.caret..].chars().next() else {
            return false;
        };
        self.text.drain(self.caret..self.caret + ch.len_utf8());
        true
    }

    pub fn delete_word_backward(&mut self) -> bool {
        if self.select_all {
            self.text.clear();
            self.caret = 0;
            self.select_all = false;
            return true;
        }
        if self.caret == 0 {
            return false;
        }
        let mut iter = self.text[..self.caret].char_indices().rev().peekable();
        // 先跳过光标前连续空白
        while let Some(&(_, ch)) = iter.peek() {
            if ch.is_whitespace() {
                iter.next();
            } else {
                break;
            }
        }
        let start = if let Some(&(first_idx, first_ch)) = iter.peek() {
            let class = classify_char(first_ch);
            let mut pos = first_idx;
            iter.next();
            for (idx, ch) in iter {
                if classify_char(ch) == class {
                    pos = idx;
                } else {
                    break;
                }
            }
            pos
        } else {
            // 光标前全为空白
            0
        };
        self.text.drain(start..self.caret);
        self.caret = start;
        true
    }

    pub fn move_left(&mut self) -> bool {
        if self.select_all {
            self.select_all = false;
            self.caret = 0;
            return true;
        }
        let Some((prev, _)) = self.text[..self.caret].char_indices().next_back() else {
            return false;
        };
        self.caret = prev;
        true
    }

    pub fn move_right(&mut self) -> bool {
        if self.select_all {
            self.select_all = false;
            self.caret = self.text.len();
            return true;
        }
        let Some(ch) = self.text[self.caret..].chars().next() else {
            return false;
        };
        self.caret += ch.len_utf8();
        true
    }

    pub fn move_home(&mut self) -> bool {
        if self.caret == 0 && !self.select_all {
            return false;
        }
        self.caret = 0;
        self.select_all = false;
        true
    }

    pub fn move_end(&mut self) -> bool {
        if self.caret == self.text.len() && !self.select_all {
            return false;
        }
        self.caret = self.text.len();
        self.select_all = false;
        true
    }

    pub fn select_all(&mut self) -> bool {
        if self.text.is_empty() || self.select_all {
            return false;
        }
        self.select_all = true;
        true
    }

    pub fn set_caret_byte(&mut self, byte_idx: usize) -> bool {
        let next = floor_char_boundary(&self.text, byte_idx);
        if self.caret == next && !self.select_all {
            return false;
        }
        self.caret = next;
        self.select_all = false;
        true
    }

    pub fn selected_or_all_text(&self) -> Option<&str> {
        if self.select_all || !self.text.is_empty() {
            Some(&self.text)
        } else {
            None
        }
    }

    pub fn set_ime_preedit(&mut self, preedit: String) -> bool {
        if !preedit.is_empty() && self.select_all {
            self.text.clear();
            self.caret = 0;
            self.select_all = false;
            self.ime_preedit = preedit;
            return true;
        }
        if self.ime_preedit == preedit {
            return false;
        }
        self.ime_preedit = preedit;
        true
    }

    pub fn clear_ime_preedit(&mut self) -> bool {
        if self.ime_preedit.is_empty() {
            return false;
        }
        self.ime_preedit.clear();
        true
    }

    pub fn display_parts(&self) -> (&str, &str, &str) {
        (
            &self.text[..self.caret],
            &self.ime_preedit,
            &self.text[self.caret..],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_ascii_cjk_emoji_and_middle_cursor() {
        let mut ed = SingleLineEditor::new(6);
        assert!(ed.insert_char('a'));
        assert!(ed.insert_char('中'));
        assert!(ed.insert_char('🚀'));
        assert!(!ed.insert_char('\n'));
        assert!(!ed.insert_char('\u{0007}'));
        assert_eq!(ed.text(), "a中🚀");
        assert_eq!(ed.caret_byte(), ed.text().len());

        assert!(ed.move_left());
        assert!(ed.insert_char('文'));
        assert_eq!(ed.text(), "a中文🚀");
        assert_eq!(ed.display_parts(), ("a中文", "", "🚀"));

        assert!(ed.insert_char('1'));
        assert!(ed.insert_char('2'));
        assert!(!ed.insert_char('3'));
        assert_eq!(ed.text(), "a中文12🚀");
    }

    #[test]
    fn navigation_backspace_delete_and_word_delete() {
        let mut ed = SingleLineEditor::with_text("hello 世界! foo-bar", 48);
        assert!(ed.delete_word_backward());
        assert_eq!(ed.text(), "hello 世界! foo-");
        assert!(ed.delete_word_backward());
        assert_eq!(ed.text(), "hello 世界! foo");
        assert!(ed.delete_word_backward());
        assert_eq!(ed.text(), "hello 世界! ");
        assert!(ed.delete_word_backward());
        assert_eq!(ed.text(), "hello 世界");
        assert!(ed.delete_word_backward());
        assert_eq!(ed.text(), "hello ");
        assert!(ed.delete_word_backward());
        assert_eq!(ed.text(), "");
        assert!(!ed.delete_word_backward());

        ed.set_text("abc");
        assert!(ed.move_home());
        assert!(!ed.move_home());
        assert!(ed.delete_forward());
        assert_eq!(ed.text(), "bc");
        assert!(ed.move_end());
        assert!(!ed.move_end());
        assert!(!ed.delete_forward());
        assert!(ed.backspace());
        assert_eq!(ed.text(), "b");
    }

    #[test]
    fn select_all_and_paste_filtering() {
        let mut ed = SingleLineEditor::with_text("old", 5);
        assert!(ed.select_all());
        assert!(!ed.select_all());
        assert_eq!(ed.selected_or_all_text(), Some("old"));

        assert!(!ed.insert_str("\r\n\u{0001}"));
        assert!(ed.is_select_all());
        assert_eq!(ed.text(), "old");

        assert!(ed.insert_str("a\tb\r\ncdef"));
        assert!(!ed.is_select_all());
        assert_eq!(ed.text(), "a bcd");

        assert!(ed.select_all());
        assert!(ed.move_left());
        assert!(!ed.is_select_all());
        assert_eq!(ed.caret_byte(), 0);

        assert!(ed.select_all());
        assert!(ed.move_right());
        assert!(!ed.is_select_all());
        assert_eq!(ed.caret_byte(), ed.text().len());

        assert!(ed.select_all());
        assert!(ed.insert_char('Z'));
        assert_eq!(ed.text(), "Z");
        assert!(ed.select_all());
        assert!(ed.backspace());
        assert_eq!(ed.text(), "");
        assert_eq!(ed.selected_or_all_text(), None);
    }

    #[test]
    fn ime_preedit_and_char_boundary_clamping() {
        let mut ed = SingleLineEditor::new(16);
        assert!(ed.is_empty_visual());
        assert!(ed.set_ime_preedit("ni hao".to_string()));
        assert_eq!(ed.ime_preedit(), "ni hao");
        assert!(!ed.is_empty_visual());
        assert_eq!(ed.display_parts(), ("", "ni hao", ""));
        assert!(ed.clear_ime_preedit());
        assert!(!ed.clear_ime_preedit());

        ed.set_text("old");
        assert!(ed.select_all());
        assert!(ed.set_ime_preedit("ni".to_string()));
        assert!(!ed.is_select_all());
        assert!(ed.text().is_empty());
        assert_eq!(ed.display_parts(), ("", "ni", ""));

        ed.set_text("你🚀好");
        // "你" 占 [0..3), "🚀" 占 [3..7), "好" 占 [7..10)
        assert!(ed.set_caret_byte(5));
        assert_eq!(ed.caret_byte(), 3);
        assert!(ed.set_ime_preedit("hao".to_string()));
        assert_eq!(ed.display_parts(), ("你", "hao", "🚀好"));
    }
}
