pub mod cycle;
pub mod db;
pub mod graph;
pub mod index;
pub mod profile;
pub mod resolve;
pub mod store;
pub mod topo;
pub mod tree;
pub mod types;

pub use cycle::{CycleCheck, detect_cycle};
pub use db::{InstalledDb, InstalledRecord};
pub use graph::DepGraph;
pub use index::{IndexPackage, LocalIndex};
pub use profile::{PhaseTiming, ProfileReport, Profiler};
pub use resolve::{ResolveError, ResolvedPlan, parse_spec, resolve};
pub use store::{HermitHome, StoreError, default_home, info as pkg_info};
pub use topo::topological_install_order;
pub use tree::format_tree;
pub use types::*;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum HermitError {
    #[error(transparent)]
    Resolve(#[from] ResolveError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Db(#[from] crate::db::DbError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Elf(#[from] hermit_elf::ElfError),
    #[error("dependency cycle detected: {0}")]
    Cycle(String),
    #[error("cannot remove `{pkg}`: required by {dependents}")]
    DeleteGuard { pkg: String, dependents: String },
    #[error("package not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Msg(String),
}
