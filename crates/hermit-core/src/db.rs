//! Installed package database.

use crate::types::PackageId;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledRecord {
    pub id: PackageId,
    pub store_path: PathBuf,
    pub provides: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InstalledDb {
    pub packages: HashMap<String, InstalledRecord>,
    pub edges: Vec<(String, String)>,
}

impl InstalledDb {
    pub fn load(db_dir: &Path) -> Result<Self, DbError> {
        let installed_path = db_dir.join("installed.json");
        let edges_path = db_dir.join("edges.json");
        if !installed_path.exists() {
            return Ok(Self::default());
        }
        let packages: HashMap<String, InstalledRecord> =
            serde_json::from_str(&fs::read_to_string(&installed_path)?)?;
        let edges: Vec<(String, String)> = if edges_path.exists() {
            serde_json::from_str(&fs::read_to_string(&edges_path)?)?
        } else {
            vec![]
        };
        Ok(Self { packages, edges })
    }

    pub fn save(&self, db_dir: &Path) -> Result<(), DbError> {
        fs::create_dir_all(db_dir)?;
        fs::write(
            db_dir.join("installed.json"),
            serde_json::to_string_pretty(&self.packages)?,
        )?;
        fs::write(
            db_dir.join("edges.json"),
            serde_json::to_string_pretty(&self.edges)?,
        )?;
        Ok(())
    }

    pub fn key(id: &PackageId) -> String {
        id.key()
    }

    pub fn find_by_name(&self, name: &str) -> Option<&InstalledRecord> {
        self.packages.values().find(|r| r.id.name == name)
    }

    pub fn insert(&mut self, record: InstalledRecord) {
        let key = Self::key(&record.id);
        self.packages.insert(key, record);
    }

    pub fn add_edge(&mut self, from: &PackageId, to: &PackageId) {
        let e = (Self::key(from), Self::key(to));
        if !self.edges.contains(&e) {
            self.edges.push(e);
        }
    }

    /// Incoming edges to `key` (packages that depend on it).
    pub fn dependents_of(&self, key: &str) -> Vec<&str> {
        self.edges
            .iter()
            .filter(|(_, to)| to == key)
            .map(|(from, _)| from.as_str())
            .collect()
    }

    pub fn in_degree(&self, key: &str) -> usize {
        self.dependents_of(key).len()
    }

    /// Deletion guard: refuse if any other installed package depends on this one.
    pub fn can_remove(&self, key: &str) -> Result<(), Vec<String>> {
        let deps: Vec<String> = self
            .dependents_of(key)
            .into_iter()
            .map(|s| s.to_string())
            .collect();
        if deps.is_empty() {
            Ok(())
        } else {
            Err(deps)
        }
    }

    pub fn remove_package(&mut self, key: &str) {
        self.packages.remove(key);
        self.edges
            .retain(|(from, to)| from != key && to != key);
    }

    /// Outgoing dependency keys for tree rendering.
    pub fn dependencies_of(&self, key: &str) -> Vec<&str> {
        self.edges
            .iter()
            .filter(|(from, _)| from == key)
            .map(|(_, to)| to.as_str())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use semver::Version;
    use tempfile::tempdir;

    #[test]
    fn deletion_guard() {
        let mut db = InstalledDb::default();
        let a = PackageId::new("app", Version::parse("1.0.0").unwrap());
        let b = PackageId::new("lib", Version::parse("1.0.0").unwrap());
        db.insert(InstalledRecord {
            id: a.clone(),
            store_path: "/s/a".into(),
            provides: vec![],
        });
        db.insert(InstalledRecord {
            id: b.clone(),
            store_path: "/s/b".into(),
            provides: vec![],
        });
        db.add_edge(&a, &b);
        assert!(db.can_remove(&b.key()).is_err());
        assert!(db.can_remove(&a.key()).is_ok());
    }

    #[test]
    fn roundtrip_save_load() {
        let dir = tempdir().unwrap();
        let mut db = InstalledDb::default();
        let a = PackageId::new("x", Version::parse("2.0.0").unwrap());
        db.insert(InstalledRecord {
            id: a,
            store_path: "/store/x".into(),
            provides: vec!["libx.so".into()],
        });
        db.save(dir.path()).unwrap();
        let loaded = InstalledDb::load(dir.path()).unwrap();
        assert!(loaded.packages.contains_key("x@2.0.0"));
    }
}
