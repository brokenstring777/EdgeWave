mod clipboard;
mod shell;
mod uri;

pub use clipboard::{copy_file_to_clipboard, copy_to_clipboard, read_clipboard_text};
pub use shell::{
    detect_rust_explorer, launch_path, launch_path_with_options, move_to_recycle_bin,
    open_folder, open_in_terminal, open_properties, reveal_in_explorer,
};
pub use uri::open_allowed_uri;
