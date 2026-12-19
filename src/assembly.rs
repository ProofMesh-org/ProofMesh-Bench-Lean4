//! Assembly eligibility for a single live task graph.
use std::collections::{BTreeSet, HashMap};

pub struct AssemblyNode<'a> {
    pub node_id: &'a str,
    pub status: &'a str,
    pub parent_node_id: Option<&'a str>,
    pub depends_on: &'a [String],
    pub shared_children: Vec<&'a str>,
    pub has_assembly_body: bool,
}

/// A planner increments the generation on every replan, even if the draft
/// happens to revert to an earlier digest. This is independent of a PM lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanRevision<'a> {
    pub generation: u64,
    pub plan_sha256: &'a str,
}

/// Require current provenance for every assembly body, including glue.
/// The caller supplies a snapshot of the selected bodies, not a log of all
/// results. This predicate neither marks leaves as verified nor accepts a root.
pub fn assemblable_for_plan(
    nodes: &[AssemblyNode<'_>],
    current: PlanRevision<'_>,
    body_revisions: &HashMap<&str, PlanRevision<'_>>,
) -> BTreeSet<String> {
    if current.generation == 0
        || current.plan_sha256.len() != 64
        || !current
            .plan_sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return BTreeSet::new();
    }
    evaluate(nodes, |id| body_revisions.get(id) == Some(&current))
}

/// The retired `assemblable_nodes` predicate over one task: a
/// node is assemblable when it carries an assembly body, every dependency is
/// assemblable, its status matches its child shape (children → DECOMPOSED,
/// no children → VERIFIED), and every child is assemblable. Any dangling
/// reference, duplicate id or dependency, or cycle collapses the whole set
/// to empty. Process all edges, including shared children, even when a
/// prerequisite is blocked. An iterative topological pass also bounds stack use.
pub fn assemblable_set(nodes: &[AssemblyNode<'_>]) -> BTreeSet<String> {
    evaluate(nodes, |_| true)
}

fn evaluate(nodes: &[AssemblyNode<'_>], current: impl Fn(&str) -> bool) -> BTreeSet<String> {
    let ids: HashMap<_, _> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.node_id, i))
        .collect();
    if ids.len() != nodes.len() || ids.contains_key("") {
        return BTreeSet::new();
    }
    let mut parents = vec![Vec::new(); nodes.len()];
    let mut pending = vec![0usize; nodes.len()];
    let mut has_children = vec![false; nodes.len()];
    let mut ready: Vec<_> = nodes
        .iter()
        .map(|n| n.has_assembly_body && current(n.node_id))
        .collect();
    for (i, node) in nodes.iter().enumerate() {
        let mut deps = BTreeSet::new();
        for dep in node.depends_on {
            let Some(&index) = ids.get(dep.as_str()) else {
                return BTreeSet::new();
            };
            if !deps.insert(index) {
                return BTreeSet::new();
            }
            parents[index].push(i);
            pending[i] += 1;
        }
        if let Some(parent) = node.parent_node_id {
            let Some(&index) = ids.get(parent) else {
                return BTreeSet::new();
            };
            parents[i].push(index);
            pending[index] += 1;
            has_children[index] = true;
        }
        let mut shared = BTreeSet::new();
        for child in &node.shared_children {
            if !shared.insert(*child) {
                return BTreeSet::new();
            }
            let Some(&index) = ids.get(child) else {
                return BTreeSet::new();
            };
            if nodes[index].parent_node_id != Some(node.node_id) {
                parents[index].push(i);
                pending[i] += 1;
            }
            has_children[i] = true;
        }
    }
    let mut stack: Vec<_> = (0..nodes.len()).filter(|&i| pending[i] == 0).collect();
    let mut processed = 0;
    let mut result = BTreeSet::new();
    while let Some(i) = stack.pop() {
        processed += 1;
        let expected = if has_children[i] {
            "DECOMPOSED"
        } else {
            "VERIFIED"
        };
        ready[i] &= nodes[i].status == expected;
        if ready[i] {
            result.insert(nodes[i].node_id.to_owned());
        }
        for &parent in &parents[i] {
            ready[parent] = ready[parent] && ready[i];
            pending[parent] -= 1;
            if pending[parent] == 0 {
                stack.push(parent);
            }
        }
    }
    if processed != nodes.len() {
        return BTreeSet::new();
    }
    result
}
