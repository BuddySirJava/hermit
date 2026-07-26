use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PackageId {
    pub name: String,
    pub version: Version,
}

impl PackageId {
    pub fn new(name: impl Into<String>, version: Version) -> Self {
        Self {
            name: name.into(),
            version,
        }
    }

    pub fn key(&self) -> String {
        format!("{}@{}", self.name, self.version)
    }
}

impl std::fmt::Display for PackageId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}@{}", self.name, self.version)
    }
}

#[derive(Debug, Clone)]
pub struct PackageNode {
    pub id: PackageId,
    pub store_path: Option<PathBuf>,
    pub provides: Vec<String>,
    pub elf_bins: Vec<PathBuf>,
    pub elf_libs: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct DependencyConstraint {
    pub name: String,
    pub req: VersionReq,
}

#[derive(Debug, Clone)]
pub struct DepEdge {
    pub from: NodeId,
    pub to: NodeId,
    pub needed: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    White,
    Gray,
    Black,
}

#[derive(Debug, Clone)]
pub struct SelectedPackage {
    pub id: PackageId,
    pub provides: Vec<String>,
    pub constraints_satisfied: Vec<DependencyConstraint>,
    pub depends_on: Vec<(String, VersionReq)>,
    pub source_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub dependencies: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub description: String,
}

impl Manifest {
    pub fn package_id(&self) -> Result<PackageId, semver::Error> {
        Ok(PackageId::new(
            self.name.clone(),
            Version::parse(&self.version)?,
        ))
    }

    pub fn dependency_reqs(&self) -> Result<Vec<(String, VersionReq)>, semver::Error> {
        self.dependencies
            .iter()
            .map(|(n, r)| Ok((n.clone(), VersionReq::parse(r)?)))
            .collect()
    }
}
