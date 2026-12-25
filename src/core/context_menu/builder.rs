mod app_items;
mod common;
mod folder_items;

use crate::core::context_menu::{ContextMenuItem, ContextMenuTarget};
use crate::core::i18n::UiLang;

pub(super) fn build_items(target: &ContextMenuTarget, lang: UiLang) -> Vec<ContextMenuItem> {
    match target {
        ContextMenuTarget::App { .. } => app_items::build_app_items(target, lang),
        ContextMenuTarget::PopoverFile { .. } => folder_items::build_popover_file_items(target, lang),
        ContextMenuTarget::Folder { .. } => folder_items::build_folder_items(target, lang),
        ContextMenuTarget::Blank { .. } => folder_items::build_blank_items(target, lang),
    }
}
