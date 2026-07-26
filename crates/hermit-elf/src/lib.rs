mod inspect;
mod patch;

pub use inspect::{ElfInfo, inspect_elf};
pub use patch::{clear_rpath_and_set_runpath, set_runpath};

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ElfError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse ELF: {0}")]
    Parse(String),
    #[error("ELF patch error: {0}")]
    Patch(String),
    #[error("invalid RUNPATH (interior nul): {0}")]
    InvalidRunpath(String),
    #[error("not a dynamic ELF: {0}")]
    NotDynamic(PathBuf),
}
