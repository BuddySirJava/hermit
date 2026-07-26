//! Dependency graph (dependent → dependency).

use crate::types::{NodeId, PackageId, PackageNode};
use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct DepGraph {
    pub nodes: Vec<PackageNode>,
    pub adj: HashMap<NodeId, Vec<(NodeId, Option<String>)>>,
    pub rev: HashMap<NodeId, Vec<NodeId>>,
    pub by_name_ver: HashMap<PackageId, NodeId>,
}

impl DepGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, node: PackageNode) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.by_name_ver.insert(node.id.clone(), id);
        self.nodes.push(node);
        self.adj.entry(id).or_default();
        self.rev.entry(id).or_default();
        id
    }

    pub fn add_edge(&mut self, from: NodeId, to: NodeId, needed: Option<String>) {
        let outs = self.adj.entry(from).or_default();
        if outs.iter().any(|(t, _)| *t == to) {
            return;
        }
        outs.push((to, needed));
        self.rev.entry(to).or_default().push(from);
        self.adj.entry(to).or_default();
        self.rev.entry(from).or_default();
    }

    pub fn in_degree(&self, id: NodeId) -> usize {
        self.rev.get(&id).map(|v| v.len()).unwrap_or(0)
    }

    pub fn out_neighbors(&self, id: NodeId) -> &[(NodeId, Option<String>)] {
        self.adj
            .get(&id)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    pub fn node(&self, id: NodeId) -> &PackageNode {
        &self.nodes[id.0 as usize]
    }

    pub fn node_mut(&mut self, id: NodeId) -> &mut PackageNode {
        &mut self.nodes[id.0 as usize]
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn edge_count(&self) -> usize {
        self.adj.values().map(|v| v.len()).sum()
    }

    pub fn find_by_name(&self, name: &str) -> Option<NodeId> {
        self.by_name_ver
            .iter()
            .find(|(pid, _)| pid.name == name)
            .map(|(_, id)| *id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use semver::Version;

    fn node(name: &str, ver: &str) -> PackageNode {
        PackageNode {
            id: PackageId::new(name, Version::parse(ver).unwrap()),
            store_path: None,
            provides: vec![],
            elf_bins: vec![],
            elf_libs: vec![],
        }
    }

    #[test]
    fn add_nodes_and_edges() {
        let mut g = DepGraph::new();
        let a = g.add_node(node("a", "1.0.0"));
        let b = g.add_node(node("b", "2.0.0"));
        g.add_edge(a, b, Some("libb.so".into()));
        assert_eq!(g.in_degree(b), 1);
        assert_eq!(g.out_neighbors(a).len(), 1);
        assert_eq!(g.edge_count(), 1);
    }
}
