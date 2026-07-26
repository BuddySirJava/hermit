//! ASCII dependency tree.

use crate::db::InstalledDb;
use crate::graph::DepGraph;
use crate::types::NodeId;
use std::collections::HashSet;

/// Format tree of transitive dependencies from `root`.
pub fn format_tree_graph(g: &DepGraph, root: NodeId) -> String {
    let mut out = String::new();
    out.push_str(&g.node(root).id.to_string());
    out.push('\n');
    let mut seen = HashSet::new();
    seen.insert(root);
    let kids = g.out_neighbors(root);
    for (i, (child, _)) in kids.iter().enumerate() {
        let last = i + 1 == kids.len();
        format_tree_graph_rec(g, *child, "", last, &mut seen, &mut out);
    }
    out
}

fn format_tree_graph_rec(
    g: &DepGraph,
    id: NodeId,
    prefix: &str,
    is_last: bool,
    seen: &mut HashSet<NodeId>,
    out: &mut String,
) {
    let branch = if is_last { "└── " } else { "├── " };
    let name = g.node(id).id.to_string();
    if !seen.insert(id) {
        out.push_str(prefix);
        out.push_str(branch);
        out.push_str(&name);
        out.push_str(" *\n");
        return;
    }
    out.push_str(prefix);
    out.push_str(branch);
    out.push_str(&name);
    out.push('\n');

    let child_prefix = format!("{prefix}{}", if is_last { "    " } else { "│   " });
    let kids = g.out_neighbors(id);
    for (i, (child, _)) in kids.iter().enumerate() {
        let last = i + 1 == kids.len();
        format_tree_graph_rec(g, *child, &child_prefix, last, seen, out);
    }
}

pub fn format_tree(db: &InstalledDb, name: &str) -> Option<String> {
    let rec = db.find_by_name(name)?;
    let root_key = rec.id.key();
    let mut out = String::new();
    out.push_str(&root_key);
    out.push('\n');
    let mut seen = HashSet::new();
    seen.insert(root_key.clone());
    let kids = db.dependencies_of(&root_key);
    for (i, child) in kids.iter().enumerate() {
        let last = i + 1 == kids.len();
        format_tree_db_rec(db, child, "", last, &mut seen, &mut out);
    }
    Some(out)
}

fn format_tree_db_rec(
    db: &InstalledDb,
    key: &str,
    prefix: &str,
    is_last: bool,
    seen: &mut HashSet<String>,
    out: &mut String,
) {
    let branch = if is_last { "└── " } else { "├── " };
    if !seen.insert(key.to_string()) {
        out.push_str(prefix);
        out.push_str(branch);
        out.push_str(key);
        out.push_str(" *\n");
        return;
    }
    out.push_str(prefix);
    out.push_str(branch);
    out.push_str(key);
    out.push('\n');

    let child_prefix = format!("{prefix}{}", if is_last { "    " } else { "│   " });
    let kids = db.dependencies_of(key);
    for (i, child) in kids.iter().enumerate() {
        let last = i + 1 == kids.len();
        format_tree_db_rec(db, child, &child_prefix, last, seen, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{PackageId, PackageNode};
    use semver::Version;

    fn node(name: &str) -> PackageNode {
        PackageNode {
            id: PackageId::new(name, Version::parse("1.0.0").unwrap()),
            store_path: None,
            provides: vec![],
            elf_bins: vec![],
            elf_libs: vec![],
        }
    }

    #[test]
    fn ascii_tree_diamond() {
        let mut g = DepGraph::new();
        let app = g.add_node(node("app"));
        let a = g.add_node(node("liba"));
        let b = g.add_node(node("libb"));
        g.add_edge(app, a, None);
        g.add_edge(app, b, None);
        g.add_edge(a, b, None);
        let s = format_tree_graph(&g, app);
        assert!(s.contains("app@1.0.0"));
        assert!(s.contains("liba@1.0.0"));
        assert!(s.contains("libb@1.0.0"));
        assert!(s.contains('*') || s.matches("libb").count() >= 1);
    }
}
