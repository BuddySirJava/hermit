//! DFS cycle detection (3-color).

use crate::graph::DepGraph;
use crate::types::{Color, NodeId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CycleCheck {
    Acyclic,
    Cycle(Vec<NodeId>),
}

pub fn detect_cycle(g: &DepGraph) -> CycleCheck {
    let n = g.nodes.len();
    let mut color = vec![Color::White; n];
    let mut parent = vec![None; n];
    for i in 0..n {
        if color[i] == Color::White
            && let CycleCheck::Cycle(c) = dfs(g, NodeId(i as u32), &mut color, &mut parent)
        {
            return CycleCheck::Cycle(c);
        }
    }
    CycleCheck::Acyclic
}

fn dfs(
    g: &DepGraph,
    u: NodeId,
    color: &mut [Color],
    parent: &mut [Option<NodeId>],
) -> CycleCheck {
    color[u.0 as usize] = Color::Gray;
    for &(v, _) in g.out_neighbors(u) {
        match color[v.0 as usize] {
            Color::Gray => {
                return CycleCheck::Cycle(reconstruct(parent, u, v));
            }
            Color::White => {
                parent[v.0 as usize] = Some(u);
                if let CycleCheck::Cycle(c) = dfs(g, v, color, parent) {
                    return CycleCheck::Cycle(c);
                }
            }
            Color::Black => {}
        }
    }
    color[u.0 as usize] = Color::Black;
    CycleCheck::Acyclic
}

fn reconstruct(parent: &[Option<NodeId>], u: NodeId, v: NodeId) -> Vec<NodeId> {
    let mut path = vec![v];
    let mut cur = u;
    path.push(cur);
    while cur != v {
        match parent[cur.0 as usize] {
            Some(p) => {
                cur = p;
                path.push(cur);
            }
            None => break,
        }
    }
    path.reverse();
    if path.first() != Some(&v) {
        path.insert(0, v);
    }
    if path.last() != Some(&v) {
        path.push(v);
    }
    path
}

pub fn format_cycle(g: &DepGraph, nodes: &[NodeId]) -> String {
    nodes
        .iter()
        .map(|id| g.node(*id).id.to_string())
        .collect::<Vec<_>>()
        .join(" → ")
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
    fn dag_is_acyclic() {
        let mut g = DepGraph::new();
        let a = g.add_node(node("a"));
        let b = g.add_node(node("b"));
        let c = g.add_node(node("c"));
        // a → b → c, a → c (diamond)
        g.add_edge(a, b, None);
        g.add_edge(b, c, None);
        g.add_edge(a, c, None);
        assert_eq!(detect_cycle(&g), CycleCheck::Acyclic);
    }

    #[test]
    fn triangle_cycle_detected() {
        let mut g = DepGraph::new();
        let a = g.add_node(node("a"));
        let b = g.add_node(node("b"));
        let c = g.add_node(node("c"));
        g.add_edge(a, b, None);
        g.add_edge(b, c, None);
        g.add_edge(c, a, None);
        match detect_cycle(&g) {
            CycleCheck::Cycle(path) => {
                assert!(path.len() >= 3);
            }
            CycleCheck::Acyclic => panic!("expected cycle"),
        }
    }
}
