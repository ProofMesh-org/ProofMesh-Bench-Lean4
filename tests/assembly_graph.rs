use bench_lean4::assembly::{assemblable_for_plan, assemblable_set, AssemblyNode, PlanRevision};
use std::collections::HashMap;

fn node<'a>(id: &'a str, parent: Option<&'a str>, status: &'a str) -> AssemblyNode<'a> {
    AssemblyNode {
        node_id: id,
        parent_node_id: parent,
        status,
        depends_on: &[],
        shared_children: vec![],
        has_assembly_body: true,
    }
}

#[test]
fn a_shared_grandchild_blocks_both_parents_and_root() {
    let deps = vec!["lemma".to_string()];
    let mut graph = [
        node("root", None, "DECOMPOSED"),
        node("left", Some("root"), "DECOMPOSED"),
        node("right", Some("root"), "DECOMPOSED"),
        node("common", Some("left"), "OPEN"),
        node("lemma", None, "VERIFIED"),
    ];
    graph[2].shared_children.push("common");
    graph[3].depends_on = &deps;
    assert_eq!(assemblable_set(&graph), ["lemma".to_owned()].into());
    graph[3].status = "VERIFIED";
    assert_eq!(assemblable_set(&graph).len(), graph.len());
    graph[4].status = "OPEN";
    assert!(assemblable_set(&graph).is_empty());
    graph[4].status = "VERIFIED";
    graph[2].has_assembly_body = false;
    let ready = assemblable_set(&graph);
    assert!(ready.contains("left"));
    assert!(!ready.contains("right"));
    assert!(!ready.contains("root"));
}

#[test]
fn malformed_graph_fails_even_with_an_unrelated_ready_node() {
    let missing = vec!["absent".to_owned()];
    let duplicate = vec!["ready".to_owned(), "ready".to_owned()];
    let mut graph = [
        node("ready", None, "VERIFIED"),
        node("blocked", None, "OPEN"),
    ];
    assert!(assemblable_set(&graph).contains("ready"));
    graph[1].depends_on = &missing;
    assert!(assemblable_set(&graph).is_empty());
    graph[1].depends_on = &duplicate;
    assert!(assemblable_set(&graph).is_empty());
    graph[1].depends_on = &[];
    graph[1].parent_node_id = Some("absent");
    assert!(assemblable_set(&graph).is_empty());
    graph[1].parent_node_id = None;
    for children in [vec!["absent"], vec!["ready", "ready"]] {
        graph[1].shared_children = children;
        assert!(assemblable_set(&graph).is_empty());
    }
    graph[1].shared_children.clear();
    for invalid in ["ready", ""] {
        graph[1].node_id = invalid;
        assert!(assemblable_set(&graph).is_empty());
    }
}

#[test]
fn cycles_in_parent_shared_and_dependency_edges_invalidate_the_graph() {
    let deps = vec!["root".to_owned()];
    let mut graph = [
        node("ready", None, "VERIFIED"),
        node("root", None, "DECOMPOSED"),
        node("child", Some("root"), "OPEN"),
    ];
    graph[2].depends_on = &deps;
    assert!(assemblable_set(&graph).is_empty());
    graph[2].depends_on = &[];
    graph[2].shared_children.push("root");
    assert!(assemblable_set(&graph).is_empty());
    graph[2].shared_children.clear();
    graph[1].parent_node_id = Some("child");
    assert!(assemblable_set(&graph).is_empty());
}

#[test]
fn old_results_for_reused_ids_never_release_a_replanned_root() {
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let first = PlanRevision {
        generation: 1,
        plan_sha256: &a,
    };
    let second = PlanRevision {
        generation: 2,
        plan_sha256: &b,
    };
    let revert = PlanRevision {
        generation: 3,
        plan_sha256: &a,
    };
    let mut graph = [
        node("root", None, "DECOMPOSED"),
        node("goal_1", Some("root"), "VERIFIED"),
    ];
    let mut bodies = HashMap::from([("root", first), ("goal_1", first)]);
    assert!(assemblable_for_plan(&graph, first, &bodies).contains("root"));
    assert!(assemblable_for_plan(&graph, revert, &bodies).is_empty());
    bodies.insert("root", second);
    assert!(assemblable_for_plan(&graph, second, &bodies).is_empty());
    bodies.insert(
        "goal_1",
        PlanRevision {
            generation: 2,
            plan_sha256: &a,
        },
    );
    assert!(assemblable_for_plan(&graph, second, &bodies).is_empty());
    bodies.insert("goal_1", second);
    assert!(assemblable_for_plan(&graph, second, &bodies).contains("root"));
    bodies.remove("root");
    assert!(!assemblable_for_plan(&graph, second, &bodies).contains("root"));
    bodies.insert("root", second);
    graph[1].status = "OPEN";
    assert!(assemblable_for_plan(&graph, second, &bodies).is_empty());
}

#[test]
fn deep_graph_is_iterative_and_independent_of_input_order() {
    let names: Vec<_> = (0..8_192).map(|n| format!("level{n}")).collect();
    let mut graph: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, id)| {
            node(
                id,
                i.checked_sub(1).map(|p| names[p].as_str()),
                if i + 1 == names.len() {
                    "VERIFIED"
                } else {
                    "DECOMPOSED"
                },
            )
        })
        .collect();
    graph.reverse();
    assert_eq!(assemblable_set(&graph).len(), names.len());
    graph[0].status = "OPEN";
    assert!(assemblable_set(&graph).is_empty());
}
