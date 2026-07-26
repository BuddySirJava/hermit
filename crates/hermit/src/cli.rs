use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "hermit")]
#[command(about = "Hermetic ELF package manager for Linux", version)]
pub struct Cli {
    /// Override HERMIT_HOME (default: ~/.local/hermit)
    #[arg(long, global = true, env = "HERMIT_HOME")]
    pub home: Option<PathBuf>,

    /// Print phase timings
    #[arg(long, global = true)]
    pub profile: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Install packages and patch DT_RUNPATH
    Install {
        /// name, name@version, or name@constraint
        #[arg(required = true)]
        packages: Vec<String>,
    },
    /// Remove packages (fails if dependents remain)
    Remove {
        #[arg(required = true)]
        packages: Vec<String>,
    },
    /// Update to newest versions that satisfy constraints
    Update {
        /// Package names (default: all installed)
        packages: Vec<String>,
    },
    /// Search the local index
    Search {
        query: String,
    },
    /// Show package metadata
    Info {
        package: String,
    },
    /// Print dependency tree
    Tree {
        package: String,
    },
}
