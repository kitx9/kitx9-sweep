//! The Unix adapter is shared by macOS and Linux.

pub use crate::unix::fs::{
    NativeFileSystem, create_private_dir, lock_exclusive, open_private_append,
};
