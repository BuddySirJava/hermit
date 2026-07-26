//! Kahn topological sort for install order.

use crate::cycle::{CycleCheck, detect_cycle};
use crate::graph::DepGraph;
use crate::types::NodeId;
use std::collections::{HashMap, VecDeque};

/// Install order with dependencies before dependents.
/// Graph edges are dependent → dependency; Kahn runs on the transpose.
pub fn topological_install_order(g: &DepGraph) -> Result<Vec<NodeId>, CycleCheck> {
    let mut in_degree: HashMap<NodeId, usize> = HashMap::new();
    let mut precede: HashMap<NodeId, Vec<NodeId>> = HashMap::new();

    for i in 0..g.nodes.len() {
        in_degree.insert(NodeId(i as u32), 0);
        precede.entry(NodeId(i as u32)).or_default();
    }

    for (from, outs) in &g.adj {
        // from = dependent, to = dependency → dependency precedes dependent
        for &(to, _) in outs {
            precede.entry(to).or_default().push(*from);
            *in_degree.entry(*from).or_default() += 1;
            in_degree.entry(to).or_default();
        }
    }

    let mut q: VecDeque<NodeId> = in_degree
        .iter()
        .filter(|&(_, d)| *d == 0)
        .map(|(id, _)| *id)
        .collect();
    // Sort initial queue by node id for determinism
    let mut initial: Vec<_> = q.drain(..).collect();
    initial.sort_by_key(|n| n.0);
    q.extend(initial);

    let mut order = Vec::new();
    while let Some(u) = q.pop_front() {
        order.push(u);
        if let Some(vs) = precede.get(&u) {
            let mut vs = vs.clone();
            vs.sort_by_key(|n| n.0);
            for v in vs {
                let d = in_degree.get_mut(&v).unwrap();
                *d -= 1;
                if *d == 0 {
                    q.push_back(v);
                }
            }
        }
    }

    if order.len() != g.nodes.len() {
        return Err(detect_cycle(g));
    }
    Ok(order)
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
    fn diamond_order_deps_first() {
        let mut g = DepGraph::new();
        let app = g.add_node(node("app"));
        let a = g.add_node(node("liba"));
        let b = g.add_node(node("libb"));
        // app needs liba, liba needs libb
        g.add_edge(app, a, None);
        g.add_edge(a, b, None);
        let order = topological_install_order(&g).unwrap();
        let pos = |name: &str| {
            order
                .iter()
                .position(|id| g.node(*id).id.name == name)
                .unwrap()
        };
        assert!(pos("libb") < pos("liba"));
        assert!(pos("liba") < pos("app"));
    }

    #[test]
    fn cycle_returns_err() {
        let mut g = DepGraph::new();
        let a = g.add_node(node("a"));
        let b = g.add_node(node("b"));
        g.add_edge(a, b, None);
        g.add_edge(b, a, None);
        assert!(topological_install_order(&g).is_err());
    }
}
