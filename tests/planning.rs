#[test]
fn skeleton_expander_extracts_holes_and_enforces_lean_guards() {
    use bench_lean4::skeleton::expand_skeleton;

    let src = "\
by
  -- outer comment mentioning have fake : True := trivial
  have h_pos : (1 : Nat) + 1 = 2 := by sorry
  /- nested /- comment -/ -/
  have h_pair : Exists fun x : Nat => x = x := sorry
  exact ⟨h_pos, h_pair⟩";
    let expanded = expand_skeleton(src, "chore", &["Init".into()], "micro_abc")
        .expect("valid 2-hole skeleton");
    assert_eq!(expanded.children.len(), 2);
    assert_eq!(expanded.children[0].hole_name.as_deref(), Some("h_pos"));
    assert_eq!(expanded.children[0].node_id, "micro_abc_1");
    assert_eq!(expanded.children[0].statement, "(1 : Nat) + 1 = 2");
    assert_eq!(expanded.children[1].hole_name.as_deref(), Some("h_pair"));
    assert_eq!(expanded.children[1].node_id, "micro_abc_2");
    assert!(expanded.glue.contains("by exact micro_abc_1"));
    assert!(expanded.glue.contains(":= micro_abc_2"));
    assert!(!expanded.glue.contains("sorry"));

    // Strings, quoted identifiers, stray sorry in comment, and duplicate names must be rejected.
    assert!(expand_skeleton("by have h : True := by sorry -- \"str\"", "chore", &[], "p").is_err());
    assert!(expand_skeleton("by have h : True := by sorry -- sorry", "chore", &[], "p").is_err());
    assert!(expand_skeleton(
        "by\n  have h : True := sorry\n  have h : True := sorry",
        "chore",
        &[],
        "p"
    )
    .is_err());
    assert!(expand_skeleton("by have by : True := sorry", "chore", &[], "p").is_err());
    assert!(expand_skeleton("by /- unclosed", "chore", &[], "p").is_err());
}

#[test]
fn shared_dependency_must_be_ready() {
    use bench_lean4::assembly::{assemblable_set, AssemblyNode};
    let mut nodes = [
        AssemblyNode {
            node_id: "root",
            parent_node_id: None,
            depends_on: &[],
            status: "DECOMPOSED",
            shared_children: vec!["leaf"],
            has_assembly_body: true,
        },
        AssemblyNode {
            node_id: "leaf",
            parent_node_id: None,
            depends_on: &[],
            status: "OPEN",
            shared_children: vec![],
            has_assembly_body: true,
        },
    ];
    assert!(assemblable_set(&nodes).is_empty());
    nodes[1].status = "VERIFIED";
    assert_eq!(assemblable_set(&nodes).len(), 2);
}
