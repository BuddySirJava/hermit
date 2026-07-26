//! SemVer resolution and dependency graph construction.

use crate::cycle::{CycleCheck, detect_cycle, format_cycle};
use crate::graph::DepGraph;
use crate::index::LocalIndex;
use crate::topo::topological_install_order;
use crate::types::{
    DependencyConstraint, NodeId, PackageId, PackageNode, SelectedPackage,
};
use semver::{Version, VersionReq};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ResolveError {
    #[error("invalid package spec `{0}`")]
    BadSpec(String),
    #[error("unsatisfiable constraints for `{name}`: {constraints}")]
    Unsatisfiable { name: String, constraints: String },
    #[error("package `{0}` not found in index")]
    NotInIndex(String),
    #[error("dependency cycle: {0}")]
    Cycle(String),
    #[error("semver error: {0}")]
    Semver(#[from] semver::Error),
    #[error("index error: {0}")]
    Index(#[from] crate::index::IndexError),
}

#[derive(Debug)]
pub struct ResolvedPlan {
    pub graph: DepGraph,
    pub order: Vec<NodeId>,
    pub selected: Vec<SelectedPackage>,
}

/// Parse `pkg`, `pkg@1.2.3`, or `pkg@>=1.0` into `(name, VersionReq)`.
pub fn parse_spec(spec: &str) -> Result<(String, VersionReq), ResolveError> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Err(ResolveError::BadSpec(spec.to_string()));
    }
    if let Some((name, ver)) = spec.split_once('@') {
        if name.is_empty() || ver.is_empty() {
            return Err(ResolveError::BadSpec(spec.to_string()));
        }
        // Bare version → exact pin; otherwise VersionReq
        let req = if Version::parse(ver).is_ok() {
            VersionReq::parse(&format!("={ver}"))?
        } else {
            VersionReq::parse(ver)?
        };
        Ok((name.to_string(), req))
    } else {
        Ok((spec.to_string(), VersionReq::STAR))
    }
}

fn select_highest(
    name: &str,
    reqs: &[VersionReq],
    index: &LocalIndex,
) -> Result<(Version, crate::index::IndexPackage), ResolveError> {
    let candidates = index.versions_of(name);
    if candidates.is_empty() {
        return Err(ResolveError::NotInIndex(name.to_string()));
    }
    let mut best: Option<(Version, crate::index::IndexPackage)> = None;
    for pkg in candidates {
        let ver = pkg.parsed_version()?;
        if reqs.iter().all(|r| r.matches(&ver)) {
            match &best {
                None => best = Some((ver, pkg.clone())),
                Some((b, _)) if &ver > b => best = Some((ver, pkg.clone())),
                _ => {}
            }
        }
    }
    best.ok_or_else(|| ResolveError::Unsatisfiable {
        name: name.to_string(),
        constraints: reqs
            .iter()
            .map(|r| r.to_string())
            .collect::<Vec<_>>()
            .join(", "),
    })
}

/// Resolve root specs against the index into a graph and install order.
pub fn resolve(specs: &[(String, VersionReq)], index: &LocalIndex) -> Result<ResolvedPlan, ResolveError> {
    // name → accumulated VersionReqs
    let mut constraints: HashMap<String, Vec<VersionReq>> = HashMap::new();
    let mut queue: VecDeque<String> = VecDeque::new();

    for (name, req) in specs {
        constraints.entry(name.clone()).or_default().push(req.clone());
        queue.push_back(name.clone());
    }

    let mut selected_map: HashMap<String, SelectedPackage> = HashMap::new();
    let mut visited: HashSet<String> = HashSet::new();

    while let Some(name) = queue.pop_front() {
        if visited.contains(&name) {
            // Re-check if new constraints invalidate previous selection
            let reqs = constraints.get(&name).cloned().unwrap_or_default();
            if let Some(sel) = selected_map.get(&name) {
                if reqs.iter().all(|r| r.matches(&sel.id.version)) {
                    continue;
                }
                // Need to re-select
                selected_map.remove(&name);
                visited.remove(&name);
            }
        }

        let reqs = constraints.get(&name).cloned().unwrap_or_default();
        let (ver, pkg) = select_highest(&name, &reqs, index)?;
        let deps = pkg.dependency_reqs()?;
        let selected = SelectedPackage {
            id: PackageId::new(name.clone(), ver),
            provides: pkg.provides.clone(),
            constraints_satisfied: reqs
                .iter()
                .map(|r| DependencyConstraint {
                    name: name.clone(),
                    req: r.clone(),
                })
                .collect(),
            depends_on: deps.clone(),
            source_dir: pkg.source_dir.clone(),
        };

        for (dep_name, dep_req) in &deps {
            constraints
                .entry(dep_name.clone())
                .or_default()
                .push(dep_req.clone());
            queue.push_back(dep_name.clone());
        }

        selected_map.insert(name.clone(), selected);
        visited.insert(name);
    }

    // Build graph
    let mut graph = DepGraph::new();
    let mut ids: HashMap<String, NodeId> = HashMap::new();
    let mut selected_vec: Vec<SelectedPackage> = selected_map.values().cloned().collect();
    selected_vec.sort_by(|a, b| a.id.name.cmp(&b.id.name));

    for sel in &selected_vec {
        let nid = graph.add_node(PackageNode {
            id: sel.id.clone(),
            store_path: None,
            provides: sel.provides.clone(),
            elf_bins: vec![],
            elf_libs: vec![],
            });
        ids.insert(sel.id.name.clone(), nid);
    }

    for sel in &selected_vec {
        let from = ids[&sel.id.name];
        for (dep_name, _) in &sel.depends_on {
            let to = *ids.get(dep_name).ok_or_else(|| {
                ResolveError::NotInIndex(dep_name.clone())
            })?;
            graph.add_edge(from, to, None);
        }
    }

    match detect_cycle(&graph) {
        CycleCheck::Acyclic => {}
        CycleCheck::Cycle(path) => {
            return Err(ResolveError::Cycle(format_cycle(&graph, &path)));
        }
    }

    let order = topological_install_order(&graph).map_err(|c| match c {
        CycleCheck::Cycle(path) => ResolveError::Cycle(format_cycle(&graph, &path)),
        CycleCheck::Acyclic => ResolveError::Cycle("inconsistent topo failure".into()),
    })?;

    Ok(ResolvedPlan {
        graph,
        order,
        selected: selected_vec,
    })
}

/// Relative `bin/` and `lib/` ELF paths under a package source directory.
pub fn discover_elfs(source_dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut bins = Vec::new();
    let mut libs = Vec::new();
    let bin_dir = source_dir.join("bin");
    let lib_dir = source_dir.join("lib");
    if bin_dir.is_dir()
        && let Ok(rd) = std::fs::read_dir(&bin_dir)
    {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() {
                bins.push(PathBuf::from("bin").join(e.file_name()));
            }
        }
    }
    if lib_dir.is_dir()
        && let Ok(rd) = std::fs::read_dir(&lib_dir)
    {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() {
                libs.push(PathBuf::from("lib").join(e.file_name()));
            }
        }
    }
    bins.sort();
    libs.sort();
    (bins, libs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::IndexPackage;
    use std::collections::HashMap;

    fn idx(packages: Vec<IndexPackage>) -> LocalIndex {
        LocalIndex::from_packages(packages)
    }

    fn pkg(
        name: &str,
        ver: &str,
        deps: &[(&str, &str)],
    ) -> IndexPackage {
        IndexPackage {
            name: name.into(),
            version: ver.into(),
            provides: vec![format!("lib{name}.so")],
            dependencies: deps
                .iter()
                .map(|(n, r)| ((*n).into(), (*r).into()))
                .collect::<HashMap<_, _>>(),
            description: String::new(),
            source_dir: PathBuf::from(format!("/tmp/{name}-{ver}")),
        }
    }

    #[test]
    fn parse_specs() {
        let (n, r) = parse_spec("curl").unwrap();
        assert_eq!(n, "curl");
        assert!(r.matches(&Version::parse("9.0.0").unwrap()));

        let (n, r) = parse_spec("openssl@3.2.0").unwrap();
        assert_eq!(n, "openssl");
        assert!(r.matches(&Version::parse("3.2.0").unwrap()));
        assert!(!r.matches(&Version::parse("3.2.1").unwrap()));

        let (n, r) = parse_spec("zlib@>=1.2.0, <2.0.0").unwrap();
        assert_eq!(n, "zlib");
        assert!(r.matches(&Version::parse("1.3.0").unwrap()));
    }

    #[test]
    fn highest_compatible_and_order() {
        let index = idx(vec![
            pkg("app", "1.0.0", &[("liba", ">=1.0.0")]),
            pkg("liba", "1.0.0", &[("libb", "^1.0")]),
            pkg("liba", "1.2.0", &[("libb", "^1.0")]),
            pkg("libb", "1.0.0", &[]),
            pkg("libb", "1.5.0", &[]),
        ]);
        let specs = vec![("app".into(), VersionReq::STAR)];
        let plan = resolve(&specs, &index).unwrap();
        let names: HashMap<_, _> = plan
            .selected
            .iter()
            .map(|s| (s.id.name.clone(), s.id.version.to_string()))
            .collect();
        assert_eq!(names["liba"], "1.2.0");
        assert_eq!(names["libb"], "1.5.0");
        let order_names: Vec<_> = plan
            .order
            .iter()
            .map(|id| plan.graph.node(*id).id.name.as_str())
            .collect();
        assert!(
            order_names.iter().position(|n| *n == "libb")
                < order_names.iter().position(|n| *n == "liba")
        );
    }

    #[test]
    fn unsatisfiable() {
        let index = idx(vec![pkg("a", "1.0.0", &[])]);
        let specs = vec![("a".into(), VersionReq::parse(">=2.0.0").unwrap())];
        assert!(matches!(
            resolve(&specs, &index),
            Err(ResolveError::Unsatisfiable { .. })
        ));
    }
}
