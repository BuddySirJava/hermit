//! Local package index (`index/packages.json`).

use crate::types::Manifest;
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IndexError {
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("package `{0}` not in index")]
    NotFound(String),
    #[error("semver: {0}")]
    Semver(#[from] semver::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexPackage {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub dependencies: HashMap<String, String>,
    #[serde(default)]
    pub description: String,
    pub source_dir: PathBuf,
}

impl IndexPackage {
    pub fn parsed_version(&self) -> Result<Version, semver::Error> {
        Version::parse(&self.version)
    }

    pub fn dependency_reqs(&self) -> Result<Vec<(String, VersionReq)>, semver::Error> {
        self.dependencies
            .iter()
            .map(|(n, r)| Ok((n.clone(), VersionReq::parse(r)?)))
            .collect()
    }

    pub fn to_manifest(&self) -> Manifest {
        Manifest {
            name: self.name.clone(),
            version: self.version.clone(),
            provides: self.provides.clone(),
            dependencies: self.dependencies.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            description: self.description.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct IndexFile {
    packages: Vec<IndexPackage>,
}

#[derive(Debug, Clone, Default)]
pub struct LocalIndex {
    pub packages: Vec<IndexPackage>,
    path: Option<PathBuf>,
}

impl LocalIndex {
    pub fn load(index_path: &Path) -> Result<Self, IndexError> {
        if !index_path.exists() {
            return Ok(Self {
                packages: vec![],
                path: Some(index_path.to_path_buf()),
            });
        }
        let text = fs::read_to_string(index_path)?;
        let file: IndexFile = serde_json::from_str(&text)?;
        Ok(Self {
            packages: file.packages,
            path: Some(index_path.to_path_buf()),
        })
    }

    pub fn save(&self) -> Result<(), IndexError> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = IndexFile {
            packages: self.packages.clone(),
        };
        let text = serde_json::to_string_pretty(&file)?;
        fs::write(path, text)?;
        Ok(())
    }

    pub fn from_packages(packages: Vec<IndexPackage>) -> Self {
        Self {
            packages,
            path: None,
        }
    }

    pub fn versions_of(&self, name: &str) -> Vec<&IndexPackage> {
        self.packages
            .iter()
            .filter(|p| p.name == name)
            .collect()
    }

    pub fn search(&self, query: &str) -> Vec<&IndexPackage> {
        let q = query.to_lowercase();
        self.packages
            .iter()
            .filter(|p| {
                p.name.to_lowercase().contains(&q)
                    || p.description.to_lowercase().contains(&q)
                    || p.provides.iter().any(|s| s.to_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn get(&self, name: &str, version: &Version) -> Option<&IndexPackage> {
        self.packages.iter().find(|p| {
            p.name == name && Version::parse(&p.version).ok().as_ref() == Some(version)
        })
    }
}
