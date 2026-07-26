//! Package store: install, remove, update.

use crate::db::{InstalledDb, InstalledRecord};
use crate::index::LocalIndex;
use crate::profile::Profiler;
use crate::resolve::{ResolvedPlan, discover_elfs, parse_spec, resolve};
use crate::types::{Manifest, PackageId};
use crate::HermitError;
use hermit_elf::clear_rpath_and_set_runpath;
use semver::VersionReq;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("db: {0}")]
    Db(#[from] crate::db::DbError),
    #[error("index: {0}")]
    Index(#[from] crate::index::IndexError),
    #[error("toml: {0}")]
    Toml(String),
    #[error("package source missing: {0}")]
    MissingSource(PathBuf),
}

pub fn default_home() -> PathBuf {
    if let Ok(h) = std::env::var("HERMIT_HOME") {
        return PathBuf::from(h);
    }
    dirs_home()
        .map(|h| h.join(".local/hermit"))
        .unwrap_or_else(|| PathBuf::from(".hermit"))
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

#[derive(Debug, Clone)]
pub struct HermitHome {
    pub root: PathBuf,
}

impl HermitHome {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn ensure_layout(&self) -> Result<(), StoreError> {
        for sub in ["store", "index", "db", "bin"] {
            fs::create_dir_all(self.root.join(sub))?;
        }
        Ok(())
    }

    pub fn store_dir(&self) -> PathBuf {
        self.root.join("store")
    }

    pub fn index_path(&self) -> PathBuf {
        self.root.join("index/packages.json")
    }

    pub fn db_dir(&self) -> PathBuf {
        self.root.join("db")
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.root.join("bin")
    }

    pub fn load_index(&self) -> Result<LocalIndex, StoreError> {
        Ok(LocalIndex::load(&self.index_path())?)
    }

    pub fn load_db(&self) -> Result<InstalledDb, StoreError> {
        Ok(InstalledDb::load(&self.db_dir())?)
    }
}

fn hash_dir(dir: &Path) -> Result<String, StoreError> {
    let mut hasher = blake3::Hasher::new();
    let mut files: Vec<PathBuf> = Vec::new();
    collect_files(dir, &mut files)?;
    files.sort();
    for f in files {
        let rel = f.strip_prefix(dir).unwrap_or(&f);
        hasher.update(rel.to_string_lossy().as_bytes());
        hasher.update(&fs::read(&f)?);
    }
    Ok(hasher.finalize().to_hex()[..16].to_string())
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), StoreError> {
    if !dir.is_dir() {
        return Ok(());
    }
    for e in fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        if p.is_dir() {
            collect_files(&p, out)?;
        } else if p.is_file() {
            out.push(p);
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), StoreError> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let from = e.path();
        let to = dst.join(e.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn is_elf(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    bytes.len() >= 4 && bytes[0..4] == [0x7f, b'E', b'L', b'F']
}

/// Install packages by name/spec into the store.
pub fn install(
    home: &HermitHome,
    specs: &[String],
    profiler: &mut Profiler,
) -> Result<Vec<PackageId>, HermitError> {
    home.ensure_layout().map_err(HermitError::Store)?;

    let parsed: Vec<(String, VersionReq)> = specs
        .iter()
        .map(|s| parse_spec(s).map_err(HermitError::Resolve))
        .collect::<Result<_, _>>()?;

    profiler.start("metadata_lookup");
    let index = home.load_index().map_err(HermitError::Store)?;
    profiler.end("metadata_lookup");

    profiler.start("resolve");
    let mut plan = resolve(&parsed, &index).map_err(HermitError::Resolve)?;
    profiler.end("resolve");

    // Discover ELF paths from package sources
    let selected_by_name: HashMap<String, _> = plan
        .selected
        .iter()
        .map(|s| (s.id.name.clone(), s.clone()))
        .collect();

    for node in &mut plan.graph.nodes {
        if let Some(sel) = selected_by_name.get(&node.id.name) {
            let (bins, libs) = discover_elfs(&sel.source_dir);
            node.elf_bins = bins;
            node.elf_libs = libs;
        }
    }

    let mut db = home.load_db().map_err(HermitError::Store)?;
    let mut installed_ids = Vec::new();

    profiler.start("patch");
    for &nid in &plan.order {
        let sel = selected_by_name
            .get(&plan.graph.node(nid).id.name)
            .expect("selected");
        let source = &sel.source_dir;
        if !source.is_dir() {
            return Err(HermitError::Store(StoreError::MissingSource(source.clone())));
        }

        let hash = hash_dir(source).map_err(HermitError::Store)?;
        let store_name = format!("{}-{}", sel.id.name, hash);
        let store_path = home.store_dir().join(&store_name);

        if !store_path.exists() {
            let tmp = home.store_dir().join(format!(".tmp-{store_name}"));
            if tmp.exists() {
                fs::remove_dir_all(&tmp).map_err(HermitError::Io)?;
            }
            copy_dir_recursive(source, &tmp).map_err(HermitError::Store)?;

            let manifest = sel;
            let m = Manifest {
                name: manifest.id.name.clone(),
                version: manifest.id.version.to_string(),
                provides: manifest.provides.clone(),
                dependencies: manifest
                    .depends_on
                    .iter()
                    .map(|(n, r)| (n.clone(), r.to_string()))
                    .collect(),
                description: String::new(),
            };
            let toml_str =
                toml::to_string_pretty(&m).map_err(|e| HermitError::Msg(e.to_string()))?;
            fs::write(tmp.join("manifest.toml"), toml_str).map_err(HermitError::Io)?;

            // Patch ELF files with RUNPATH of transitive deps' lib dirs
            let runpath = build_runpath(&plan, nid, &db, home)?;
            patch_package_elfs(&tmp, &runpath)?;

            fs::rename(&tmp, &store_path).map_err(HermitError::Io)?;
        }

        // Symlink bins
        let pkg_bin = store_path.join("bin");
        if pkg_bin.is_dir() {
            for e in fs::read_dir(&pkg_bin).map_err(HermitError::Io)? {
                let e = e.map_err(HermitError::Io)?;
                let target = e.path();
                let link = home.bin_dir().join(e.file_name());
                if link.exists() || link.symlink_metadata().is_ok() {
                    let _ = fs::remove_file(&link);
                }
                symlink(&target, &link).map_err(HermitError::Io)?;
            }
        }

        plan.graph.node_mut(nid).store_path = Some(store_path.clone());

        let record = InstalledRecord {
            id: sel.id.clone(),
            store_path: store_path.clone(),
            provides: sel.provides.clone(),
        };
        // Replace older version of same name if present
        if let Some(old) = db.find_by_name(&sel.id.name) {
            let old_key = old.id.key();
            db.remove_package(&old_key);
        }
        db.insert(record);
        installed_ids.push(sel.id.clone());
    }

    // Record edges for all selected packages
    for sel in &plan.selected {
        for (dep_name, _) in &sel.depends_on {
            if let Some(dep) = plan.selected.iter().find(|s| s.id.name == *dep_name) {
                db.add_edge(&sel.id, &dep.id);
            }
        }
    }

    db.save(&home.db_dir())?;
    profiler.end("patch");

    profiler.set_graph_stats(plan.graph.len(), plan.graph.edge_count());
    Ok(installed_ids)
}

fn build_runpath(
    plan: &ResolvedPlan,
    nid: crate::types::NodeId,
    _db: &InstalledDb,
    _home: &HermitHome,
) -> Result<String, HermitError> {
    // Transitive dependencies' store lib paths (already installed earlier in order)
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    let mut stack: Vec<_> = plan
        .graph
        .out_neighbors(nid)
        .iter()
        .map(|(t, _)| *t)
        .collect();
    while let Some(dep) = stack.pop() {
        if !seen.insert(dep) {
            continue;
        }
        for (t, _) in plan.graph.out_neighbors(dep) {
            stack.push(*t);
        }
        if let Some(sp) = &plan.graph.node(dep).store_path {
            let lib = sp.join("lib");
            if lib.is_dir() {
                paths.push(lib.to_string_lossy().to_string());
            }
        }
    }
    paths.sort();
    paths.dedup();
    Ok(paths.join(":"))
}

fn patch_package_elfs(pkg_root: &Path, runpath: &str) -> Result<(), HermitError> {
    for sub in ["bin", "lib"] {
        let dir = pkg_root.join(sub);
        if !dir.is_dir() {
            continue;
        }
        for e in fs::read_dir(&dir).map_err(HermitError::Io)? {
            let e = e.map_err(HermitError::Io)?;
            let path = e.path();
            if path.is_file() && is_elf(&path) {
                // Empty runpath is fine for leaf libs with no deps
                clear_rpath_and_set_runpath(&path, runpath).map_err(HermitError::Elf)?;
            }
        }
    }
    Ok(())
}

/// Remove packages by name if nothing depends on them.
pub fn remove(home: &HermitHome, names: &[String]) -> Result<Vec<String>, HermitError> {
    home.ensure_layout().map_err(HermitError::Store)?;
    let mut db = home.load_db().map_err(HermitError::Store)?;
    let mut removed = Vec::new();

    for name in names {
        let Some(rec) = db.find_by_name(name).cloned() else {
            return Err(HermitError::NotFound(name.clone()));
        };
        let key = rec.id.key();
        if let Err(dependents) = db.can_remove(&key) {
            return Err(HermitError::DeleteGuard {
                pkg: key,
                dependents: dependents.join(", "),
            });
        }

        // Remove bin symlinks pointing into this store
        if let Ok(rd) = fs::read_dir(home.bin_dir()) {
            for e in rd.flatten() {
                let link = e.path();
                if let Ok(target) = fs::read_link(&link)
                    && target.starts_with(&rec.store_path)
                {
                    let _ = fs::remove_file(&link);
                }
            }
        }

        if rec.store_path.exists() {
            fs::remove_dir_all(&rec.store_path).map_err(HermitError::Io)?;
        }
        db.remove_package(&key);
        removed.push(key);
    }

    db.save(&home.db_dir())?;
    Ok(removed)
}

/// Re-resolve and reinstall to newest versions that still satisfy constraints.
pub fn update(
    home: &HermitHome,
    names: &[String],
    profiler: &mut Profiler,
) -> Result<Vec<PackageId>, HermitError> {
    let db = home.load_db().map_err(HermitError::Store)?;
    let specs: Vec<String> = if names.is_empty() {
        db.packages
            .values()
            .map(|r| r.id.name.clone())
            .collect()
    } else {
        names.to_vec()
    };
    install(home, &specs, profiler)
}

pub fn info(home: &HermitHome, name: &str) -> Result<String, HermitError> {
    let db = home.load_db().map_err(HermitError::Store)?;
    if let Some(rec) = db.find_by_name(name) {
        let key = rec.id.key();
        let deps = db.dependencies_of(&key);
        let dependents = db.dependents_of(&key);
        return Ok(format!(
            "name: {}\nversion: {}\nstore: {}\nprovides: {}\ndepends: {}\nrequired-by: {}\n",
            rec.id.name,
            rec.id.version,
            rec.store_path.display(),
            rec.provides.join(", "),
            deps.join(", "),
            dependents.join(", "),
        ));
    }
    let index = home.load_index().map_err(HermitError::Store)?;
    let vers = index.versions_of(name);
    if vers.is_empty() {
        return Err(HermitError::NotFound(name.to_string()));
    }
    let mut out = format!("package `{name}` (not installed), available:\n");
    for p in vers {
        out.push_str(&format!(
            "  {} - {}\n",
            p.version,
            if p.description.is_empty() {
                "(no description)"
            } else {
                &p.description
            }
        ));
    }
    Ok(out)
}
