//! The Unix adapter is shared by macOS and Linux.

pub use crate::unix::fs::{NativeFileSystem, create_private_dir, open_private_append};
