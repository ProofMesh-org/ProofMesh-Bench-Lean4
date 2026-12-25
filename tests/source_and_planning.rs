use bench_lean4::assembly::{assemblable_set, validate_assembly_graph, AssemblyNode};
use bench_lean4::planning::{
    build_decomposition_draft, build_leaf_draft, check_draft_replay, check_receipt_work_version,
    verify_source, DecompositionDraftInput, LeafDraftInput, ReplayOutcome, SourceDelivery,
    SourceRef,
};
use bench_lean4::sha256::sha256_hex;
use bench_lean4::skeleton::{
    check_child_statement_attributes, check_scoped_fragment, contains_placeholder_token,
    expand_skeleton, visible_lean_source,
};

const SAMPLE_725_REPORT: &str = "{\n  \"proof_status\": \"numerical\",\n  \"rough_control_verdict\": \"negative_finding\",\n  \"samples\": [1000, 1002]\n}\n";

fn accepted_source() -> (SourceDelivery, SourceRef) {
    let digest = sha256_hex(SAMPLE_725_REPORT.as_bytes());
    let delivery = SourceDelivery {
        project_id: "alpha".into(),
        work_id: "probe".into(),
        delivery_id: "del-001".into(),
        version: 1,
        review_status: "accepted".into(),
        verification_status: "unverified".into(),
        evidence_level: "numerical".into(),
        content: SAMPLE_725_REPORT.into(),
        content_sha256: digest.clone(),
    };
    let expected = SourceRef {
        project_id: "alpha".into(),
        delivery_id: "del-001".into(),
        version: 1,
        expected_content_sha256: digest,
    };
    (delivery, expected)
}

#[test]
fn sha256_matches_standard_and_workbench_example_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    // Matches examples/request.json content_sha256 = sha256("lean4-proof").
    assert_eq!(
        sha256_hex(b"lean4-proof"),
        "5d662fe352e21e04c5597d608de7350a8ebfa1df9f52a397cc70d04c8daa10d6"
    );
}

#[test]
fn verify_source_enforces_project_version_review_and_digest() {
    let (delivery, expected) = accepted_source();
    let verified = verify_source(&delivery, &expected).expect("valid accepted source");
    assert_eq!(verified.evidence_level, "numerical");
    assert_eq!(verified.version, 1);

    let mut wrong_project = delivery.clone();
    wrong_project.project_id = "beta".into();
    assert!(verify_source(&wrong_project, &expected).is_err());

    let mut pending = delivery.clone();
    pending.review_status = "pending".into();
    assert!(verify_source(&pending, &expected).is_err());

    let mut wrong_version = delivery.clone();
    wrong_version.version = 2;
    assert!(verify_source(&wrong_version, &expected).is_err());

    let mut tampered = delivery.clone();
    tampered.content.push(' ');
    assert!(verify_source(&tampered, &expected).is_err());

    let mut wrong_ref = expected.clone();
    wrong_ref.expected_content_sha256 = sha256_hex(b"other");
    assert!(verify_source(&delivery, &wrong_ref).is_err());
}

#[test]
fn decomposition_draft_preserves_source_evidence_and_is_unverified() {
    let (delivery, expected) = accepted_source();
    let verified = verify_source(&delivery, &expected).unwrap();
    let skeleton = "\
by
  have h_gap_1000 : (1000 : Nat) % 2 = 0 := by sorry
  have h_gap_1002 : (1002 : Nat) % 2 = 0 := by sorry
  exact And.intro h_gap_1000 h_gap_1002
";
    let input = DecompositionDraftInput {
        project_id: "alpha".into(),
        work_id: "theorem".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-decomp-1".into(),
        prefix: "sample_gap".into(),
        difficulty: "chore".into(),
        imports: vec!["Init".into()],
        skeleton_source: skeleton.into(),
        source: Some(verified),
    };
    let draft = build_decomposition_draft(&input).expect("valid decomposition draft");
    assert_eq!(draft.kind, "decomposition");
    assert_eq!(draft.evidence_level, "planning_draft");
    assert_eq!(draft.verification_status, "unverified");
    assert_eq!(draft.children.len(), 2);
    assert_eq!(draft.children[0].node_id, "sample_gap_1");
    assert_eq!(draft.children[1].node_id, "sample_gap_2");
    assert!(draft.content.ends_with('\n'));
    assert!(draft.content.contains("\"evidence_level\":\"numerical\""));
    assert!(draft
        .content
        .contains("\"verification_status\":\"unverified\""));
    assert_eq!(draft.content_sha256, sha256_hex(draft.content.as_bytes()));

    // Deterministic replay produces byte-identical content; 1-byte mutation conflicts.
    let replay = build_decomposition_draft(&input).unwrap();
    assert_eq!(
        check_draft_replay(&draft, &replay).unwrap(),
        ReplayOutcome::IdenticalReplay
    );
    let mut changed = input;
    changed.skeleton_source = skeleton.replace("1002", "1004");
    let modified = build_decomposition_draft(&changed).unwrap();
    assert_eq!(
        check_draft_replay(&draft, &modified).unwrap(),
        ReplayOutcome::RequestIdConflict
    );
}

#[test]
fn leaf_draft_rejects_sorry_and_stays_unverified() {
    let base = LeafDraftInput {
        project_id: "alpha".into(),
        work_id: "leaf-1".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-leaf-1".into(),
        frozen_statement: "theorem even_1000 : (1000 : Nat) % 2 = 0".into(),
        imports: vec!["Init".into()],
        proof_body: "by decide".into(),
        source: None,
    };
    let ok = build_leaf_draft(&base).expect("valid leaf candidate");
    assert_eq!(ok.kind, "leaf_proof");
    assert_eq!(ok.verification_status, "unverified");
    assert_eq!(ok.content_sha256, sha256_hex(ok.content.as_bytes()));

    let mut with_sorry = base.clone();
    with_sorry.proof_body = "by sorry".into();
    assert!(build_leaf_draft(&with_sorry).is_err());

    let mut with_admit = base;
    with_admit.proof_body = "by admit".into();
    assert!(build_leaf_draft(&with_admit).is_err());
}

#[test]
fn replan_receipt_version_and_graph_edge_cases() {
    assert!(check_receipt_work_version(2, 2).is_ok());
    assert!(check_receipt_work_version(1, 2).is_err());

    // Duplicate shared_children collapses the graph just like duplicate depends_on.
    let nodes = [
        AssemblyNode {
            node_id: "root",
            parent_node_id: None,
            depends_on: &[],
            status: "DECOMPOSED",
            shared_children: vec!["leaf", "leaf"],
            has_assembly_body: true,
        },
        AssemblyNode {
            node_id: "leaf",
            parent_node_id: None,
            depends_on: &[],
            status: "VERIFIED",
            shared_children: vec![],
            has_assembly_body: true,
        },
    ];
    assert!(assemblable_set(&nodes).is_empty());

    // Multi-layer cycle collapses to empty.
    let d_a = vec!["b".to_string()];
    let d_b = vec!["a".to_string()];
    let cyclic = [
        AssemblyNode {
            node_id: "a",
            parent_node_id: None,
            depends_on: &d_a,
            status: "VERIFIED",
            shared_children: vec![],
            has_assembly_body: true,
        },
        AssemblyNode {
            node_id: "b",
            parent_node_id: None,
            depends_on: &d_b,
            status: "VERIFIED",
            shared_children: vec![],
            has_assembly_body: true,
        },
    ];
    assert!(assemblable_set(&cyclic).is_empty());
}

#[test]
fn hardening_string_literal_bypass_sorryax_scope_forged_source_imports_and_prefix() {
    use bench_lean4::planning::VerifiedSource;

    // 1. String literals containing "--" or "/-" must never mask sorry/admit/sorryAx.
    for tricky_body in [
        "by let _ := \"--\"; sorry",
        "by let _ := \"/-\"; sorry; let _ := \"-/\"",
        "by exact sorryAx _ false",
        "by end ProofMesh",
        "export Nat (add)",
    ] {
        let res = build_leaf_draft(&LeafDraftInput {
            project_id: "alpha".into(),
            work_id: "leaf-1".into(),
            work_version: 1,
            lease_epoch: 1,
            request_id: "req-tricky".into(),
            frozen_statement: "theorem t : True".into(),
            imports: vec!["Init".into()],
            proof_body: tricky_body.into(),
            source: None,
        });
        assert!(res.is_err(), "expected rejection for: {tricky_body}");
    }

    // 2. admit in decomposition glue must be rejected.
    let admit_skel = build_decomposition_draft(&DecompositionDraftInput {
        project_id: "alpha".into(),
        work_id: "thm-admit".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-admit".into(),
        prefix: "gap".into(),
        difficulty: "chore".into(),
        imports: vec!["Init".into()],
        skeleton_source:
            "by\n  have h1 : True := by sorry\n  have h2 : True := by admit\n  exact h1\n".into(),
        source: None,
    });
    assert!(admit_skel.is_err());

    // 3. Forged VerifiedSource (invalid digest / version <= 0) is rejected.
    let forged = VerifiedSource {
        project_id: "alpha".into(),
        work_id: "probe".into(),
        delivery_id: "del-1".into(),
        version: 0,
        evidence_level: "numerical".into(),
        content_sha256: "not-a-sha".into(),
    };
    assert!(build_leaf_draft(&LeafDraftInput {
        project_id: "alpha".into(),
        work_id: "leaf-forged".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-forged".into(),
        frozen_statement: "theorem t : True".into(),
        imports: vec!["Init".into()],
        proof_body: "by trivial".into(),
        source: Some(forged),
    })
    .is_err());

    // 4. Invalid imports and non-Lean prefixes are rejected.
    assert!(build_leaf_draft(&LeafDraftInput {
        project_id: "alpha".into(),
        work_id: "leaf-imp".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-imp".into(),
        frozen_statement: "theorem t : True".into(),
        imports: vec!["bad,module".into()],
        proof_body: "by trivial".into(),
        source: None,
    })
    .is_err());

    assert!(build_decomposition_draft(&DecompositionDraftInput {
        project_id: "alpha".into(),
        work_id: "thm-prefix".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-prefix".into(),
        prefix: "bad-prefix".into(),
        difficulty: "chore".into(),
        imports: vec!["Init".into()],
        skeleton_source: "by\n  have h1 : True := by sorry\n  exact h1\n".into(),
        source: None,
    })
    .is_err());
}

#[test]
fn issue_3_rejects_comment_only_frozen_statement_and_proof_body() {
    let valid = LeafDraftInput {
        project_id: "alpha".into(),
        work_id: "leaf-comment".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-comment-ok".into(),
        frozen_statement: "theorem t : True /- documented -/".into(),
        imports: vec!["Init".into()],
        proof_body: "-- comment\nby trivial".into(),
        source: None,
    };
    assert!(build_leaf_draft(&valid).is_ok());

    for bad_stmt in [
        "/- later -/",
        "-- todo",
        "/- unclosed",
        "   \n-- only comment\n",
    ] {
        let mut input = valid.clone();
        input.frozen_statement = bad_stmt.into();
        assert!(
            build_leaf_draft(&input).is_err(),
            "expected comment-only frozen_statement rejection: {bad_stmt:?}"
        );
    }

    for bad_body in ["/- later -/", "-- todo", "/- nested /- comment -/ -/"] {
        let mut input = valid.clone();
        input.proof_body = bad_body.into();
        assert!(
            build_leaf_draft(&input).is_err(),
            "expected comment-only proof_body rejection: {bad_body:?}"
        );
    }
}

#[test]
fn issue_4_preserves_string_literals_and_blocks_lexer_bypasses() {
    let base = LeafDraftInput {
        project_id: "alpha".into(),
        work_id: "leaf-lex".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-lex".into(),
        frozen_statement: "theorem t : True".into(),
        imports: vec!["Init".into()],
        proof_body: String::new(),
        source: None,
    };

    // Normal string/char literals containing placeholder or scope words must not false-positive.
    for ok_body in [
        "by let s := \"sorry\"; trivial",
        "by let s := \"admit sorryAx end export\"; trivial",
        "by let r := r#\"-- sorry\"#; trivial",
        "by let c := '\\''; let q := '\"'; trivial",
        "by have h' : True := trivial; exact h'",
    ] {
        let mut input = base.clone();
        input.proof_body = ok_body.into();
        let draft = build_leaf_draft(&input)
            .unwrap_or_else(|err| panic!("expected literal body to pass ({ok_body}): {err:?}"));
        assert_eq!(draft.verification_status, "unverified");
    }

    // Raw strings, guillemet names, escaped quotes, unclosed literals, and interpolations
    // must never hide real placeholders.
    for bad_body in [
        "by have «--» := True; sorry",
        "by let s := r#\"a\"--\"#; admit",
        "by let c := '\\\"'; let s := \" --\"; sorry",
        "by let s := \"unterminated",
        "by let s := s!\"{sorry}\"; trivial",
        "by exact «sorryAx» _ false",
        "by exact «sorry»",
    ] {
        let mut input = base.clone();
        input.proof_body = bad_body.into();
        assert!(
            build_leaf_draft(&input).is_err(),
            "expected lexer bypass rejection: {bad_body}"
        );
    }
}

#[test]
fn issue_5_rejects_subgoal_name_capture_and_keeps_non_colliding_replay_stable() {
    let base = DecompositionDraftInput {
        project_id: "alpha".into(),
        work_id: "thm-name".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-name".into(),
        prefix: "goal".into(),
        difficulty: "chore".into(),
        imports: vec!["Init".into()],
        skeleton_source: String::new(),
        source: None,
    };

    // Local `have goal_2` in skeleton collides with generated child ID `goal_2`.
    let mut local_capture = base.clone();
    local_capture.skeleton_source = "\
by
  have h1 : True := by sorry
  have goal_2 : True := by trivial
  have h2 : (1 : Nat) = 1 := by sorry
  exact h2
"
    .into();
    assert!(build_decomposition_draft(&local_capture).is_err());

    // Hole named `goal_1` itself collides with generated `goal_1`.
    let mut hole_self_capture = base.clone();
    hole_self_capture.skeleton_source =
        "by\n  have goal_1 : True := by sorry\n  exact goal_1\n".into();
    assert!(build_decomposition_draft(&hole_self_capture).is_err());

    // Import segment matching generated child ID must also be rejected.
    let mut import_capture = base.clone();
    import_capture.imports = vec!["Mathlib.goal_1".into()];
    import_capture.skeleton_source = "by\n  have h1 : True := by sorry\n  exact h1\n".into();
    assert!(build_decomposition_draft(&import_capture).is_err());

    // Similar non-colliding names (`goal_10`, `goal_2'`, comment `-- goal_2`) remain accepted and deterministic.
    let mut non_colliding = base;
    non_colliding.skeleton_source = "\
by
  -- comment mentioning goal_2 must not block
  have goal_10 : True := by trivial
  have goal_2' : True := by trivial
  have h1 : True := by sorry
  have h2 : (1 : Nat) = 1 := by sorry
  exact h2
"
    .into();
    let d1 = build_decomposition_draft(&non_colliding).expect("non-colliding names should pass");
    let d2 = build_decomposition_draft(&non_colliding).unwrap();
    assert_eq!(d1.children[0].node_id, "goal_1");
    assert_eq!(d1.children[1].node_id, "goal_2");
    assert_eq!(
        check_draft_replay(&d1, &d2).unwrap(),
        ReplayOutcome::IdenticalReplay
    );
}

#[test]
fn basic_lean_578_585_block_comment_nesting_and_utf8_offsets() {
    // Depth-0 `/-` always consumes the 3rd char before `finishCommentBlock 1`,
    // so `/-/- -/` closes at depth 0 and exposes following code.
    let sneaky_sorry = "by\n  /-/- -/\n  sorry\n  -- -/\n  trivial";
    assert_eq!(contains_placeholder_token(sneaky_sorry), Ok(true));
    let sneaky_leaf = build_leaf_draft(&LeafDraftInput {
        project_id: "alpha".into(),
        work_id: "leaf-comment-desync".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-comment-desync-1".into(),
        frozen_statement: "theorem t : True".into(),
        imports: vec!["Init".into()],
        proof_body: sneaky_sorry.into(),
        source: None,
    });
    assert!(sneaky_leaf.is_err());

    let sneaky_scope = "by\n  /-/- -/\n  end ProofMesh\n  -- -/\n  trivial";
    assert!(check_scoped_fragment(sneaky_scope, "proof_body", false).is_err());

    // Exact balanced cases under Lean 4 Basic.lean:578-585.
    for balanced in [
        "/-/-/",
        "/--/ doc -- -/",
        "/- /--/ -/",
        "/--/- -/ -/",
        "/-\n-/",
    ] {
        let vis = visible_lean_source(balanced)
            .unwrap_or_else(|err| panic!("expected balanced comment ({balanced:?}): {err:?}"));
        assert_eq!(vis.len(), balanced.len());
        assert!(vis.trim().is_empty());
    }
    assert_eq!(visible_lean_source("/-\n-/").unwrap(), "  \n  ");

    // Exact unbalanced cases under Lean 4 Basic.lean:578-585 (including unmatched `-/`).
    for unbalanced in ["/-/", "/--/", "/-!/", "/-", "-/", "/- /-/- -/ -/"] {
        assert!(
            visible_lean_source(unbalanced).is_err(),
            "expected unbalanced comment error for {unbalanced:?}"
        );
    }

    // Multi-byte UTF-8 3rd character after depth-0 `/-` preserves exact byte offsets.
    let utf8_simple = "by /-α-/ trivial";
    let vis_simple = visible_lean_source(utf8_simple).expect("valid utf8 3rd char");
    assert_eq!(vis_simple.len(), utf8_simple.len());
    assert_eq!(vis_simple, "by        trivial");

    let utf8_nested = "by /-α/- -/ -/ trivial";
    let vis_nested = visible_lean_source(utf8_nested).expect("valid utf8 nested comment");
    assert_eq!(vis_nested.len(), utf8_nested.len());
    assert!(vis_nested.starts_with("by "));
    assert!(vis_nested.ends_with(" trivial"));
    let masked_mid = &vis_nested[3..vis_nested.len() - " trivial".len()];
    assert!(masked_mid.bytes().all(|b| b == b' '));
}

#[test]
fn c026_frame_stack_scope_guard_and_nb_j2_01_child_attributes() {
    // Reject all C-026 zero-quote scope/visibility/executor-identifier payloads.
    for bad in [
        "private def x := 1",
        "protected def x := 1",
        "scoped def x := 1",
        "def proofMeshExecutorExpectedType_0 : Prop := True",
        "def Foo.proofMeshExecutorExpectedType_0 : Prop := True",
        "def «proofMeshExecutorExpectedType_0» : Prop := True",
        "by trivial; section",
        "section A\nend B",
        "section\nend A",
        "namespace\nend",
        "mutual\ndef a := 0\nend",
        "noncomputable section\nend",
        "public section\nend",
        ";section A\nend A",
        ";end ProofMesh",
        "section ProofMesh\nend ProofMesh",
        "namespace ProofMesh.Shared\nend ProofMesh.Shared",
        "open; scoped def x := 1",
        "instance : Inhabited Unit := ⟨()⟩",
        "local instance : Inhabited Unit := ⟨()⟩; def x := 1",
    ] {
        assert!(
            check_scoped_fragment(bad, "proof_body", false).is_err(),
            "expected scope rejection for: {bad:?}"
        );
    }

    // Reject excessive nesting depth (>= 120 frames).
    let opens = "section\n".repeat(121);
    let closes = "end\n".repeat(121);
    let deep = format!("{opens}trivial\n{closes}");
    assert!(check_scoped_fragment(&deep, "proof_body", false).is_err());

    // Legitimate balanced scopes, `open scoped`, and `local instance` remain accepted.
    for good in [
        "section S\n  open scoped BigOperators\n  local instance : Inhabited Unit := ⟨()⟩\nend S",
        "local noncomputable instance : Inhabited Unit := ⟨()⟩",
        "noncomputable local instance : Inhabited Unit := ⟨()⟩",
        "section\n  trivial\nend",
        "namespace Foo.Bar\n  def x := 1\nend Foo.Bar",
        "section A\n  trivial\nend",
        "by\n  open scoped BigOperators in exact trivial",
    ] {
        assert!(
            check_scoped_fragment(good, "proof_body", false).is_ok(),
            "expected valid scoped fragment to pass: {good:?}"
        );
    }

    // NB-J2-01: reject `@[simp]` and any `@[...]` attribute on child statements.
    assert!(check_child_statement_attributes("@[simp] True", "child statement").is_err());
    assert!(check_child_statement_attributes("@[inline] True", "child statement").is_err());
    assert!(check_child_statement_attributes("True -- @[simp]", "child statement").is_err());
    assert!(check_child_statement_attributes("True", "child statement").is_ok());

    for bad_skel in [
        "by\n  have h : @[simp] True := by sorry\n  exact h\n",
        "by\n  have h : @[inline] True := by sorry\n  exact h\n",
        "by\n  have h : True -- @[simp]\n    := by sorry\n  exact h\n",
    ] {
        assert!(
            expand_skeleton(bad_skel, "chore", &["Init".into()], "p").is_err(),
            "expected expand_skeleton to reject child attribute in: {bad_skel:?}"
        );
        let draft = build_decomposition_draft(&DecompositionDraftInput {
            project_id: "alpha".into(),
            work_id: "thm-attr".into(),
            work_version: 1,
            lease_epoch: 1,
            request_id: "req-attr".into(),
            prefix: "p".into(),
            difficulty: "chore".into(),
            imports: vec!["Init".into()],
            skeleton_source: bad_skel.into(),
            source: None,
        });
        assert!(
            draft.is_err(),
            "expected build_decomposition_draft to reject child attribute in: {bad_skel:?}"
        );
    }
}

#[test]
fn char_literal_and_raw_string_hashes_prevent_postfix_prime_masking() {
    let base = LeafDraftInput {
        project_id: "alpha".into(),
        work_id: "leaf-char".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-char".into(),
        frozen_statement: "theorem t : True".into(),
        imports: vec!["Init".into()],
        proof_body: String::new(),
        source: None,
    };

    // Postfix primes `(f)' ... (g)'` must NEVER mask intermediate `sorry` or `end ProofMesh`.
    let prime_sorry = "by let x := (f)'\n  sorry\n  let y := (g)'\n  trivial";
    assert_eq!(contains_placeholder_token(prime_sorry), Ok(true));
    let mut bad_prime_sorry = base.clone();
    bad_prime_sorry.proof_body = prime_sorry.into();
    assert!(build_leaf_draft(&bad_prime_sorry).is_err());

    let prime_scope = "by let x := (f)'; end ProofMesh; let y := (g)'";
    assert!(check_scoped_fragment(prime_scope, "proof_body", false).is_err());
    let mut bad_prime_scope = base.clone();
    bad_prime_scope.proof_body = prime_scope.into();
    assert!(build_leaf_draft(&bad_prime_scope).is_err());

    // Non-char postfix primes `(f)' + (g)'` must return Ok(0), NOT Err(unclosed).
    let mut ok_primes = base.clone();
    ok_primes.proof_body = "by let x := (f)' + (g)'; trivial".into();
    assert!(build_leaf_draft(&ok_primes).is_ok());

    // Valid Lean 4 single-char literals and identifier primes remain accepted.
    for ok_char_body in [
        "by let a := '\\''; let b := '\"'; let c := '\\\"'; trivial",
        "by let d := '\\x22'; let e := '\\u0022'; let f := 'α'; trivial",
        "by have h' : True := trivial; exact h'",
    ] {
        let mut ok_chars = base.clone();
        ok_chars.proof_body = ok_char_body.into();
        assert!(
            build_leaf_draft(&ok_chars).is_ok(),
            "expected valid char literal body to pass: {ok_char_body:?}"
        );
    }

    // Lean 4 raw strings require `hashes >= 1`; `r"\"` is an escaped regular string.
    for bad_raw in [
        "by let s := r\"\\\" /-\";\n  sorry\n-- -/",
        "by let s := r\"\\\" /-\n  sorry\n  -/",
        "by let r := r#\"\\\"#; sorry",
    ] {
        let mut input = base.clone();
        input.proof_body = bad_raw.into();
        assert!(
            build_leaf_draft(&input).is_err(),
            "expected raw-string bypass rejection for: {bad_raw:?}"
        );
    }

    let mut ok_raw = base;
    ok_raw.proof_body = "by let r := r#\"\\\" -- sorry\"#; trivial".into();
    assert!(build_leaf_draft(&ok_raw).is_ok());
}

#[test]
fn planning_381_normalizes_imports_and_c034_parity() {
    let skeleton = "by\n  have h1 : True := by sorry\n  exact h1\n";
    let draft_a = build_decomposition_draft(&DecompositionDraftInput {
        project_id: "alpha".into(),
        work_id: "thm-norm".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-norm".into(),
        prefix: "norm".into(),
        difficulty: "hard".into(),
        imports: vec!["Mathlib".into(), "Init".into(), "Init".into()],
        skeleton_source: skeleton.into(),
        source: None,
    })
    .expect("hard difficulty and unsorted duplicate imports must normalize");

    let draft_b = build_decomposition_draft(&DecompositionDraftInput {
        project_id: "alpha".into(),
        work_id: "thm-norm".into(),
        work_version: 1,
        lease_epoch: 1,
        request_id: "req-norm".into(),
        prefix: "norm".into(),
        difficulty: "hard".into(),
        imports: vec!["Init".into(), "Mathlib".into()],
        skeleton_source: skeleton.into(),
        source: None,
    })
    .expect("canonical imports must build cleanly");

    assert_eq!(draft_a.children[0].difficulty, "hard");
    assert_eq!(draft_a.content, draft_b.content);
    assert_eq!(draft_a.content_sha256, draft_b.content_sha256);
    assert!(draft_a
        .content
        .contains("\"imports\":[\"Init\",\"Mathlib\"]"));
    assert_eq!(
        check_draft_replay(&draft_a, &draft_b).unwrap(),
        ReplayOutcome::IdenticalReplay
    );
    assert!(expand_skeleton(skeleton, "extreme", &["Init".into()], "p").is_err());

    // C-034 parity: validate_assembly_graph mirrors pm-domain::assembly.
    let valid_nodes = [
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
    assert!(validate_assembly_graph(&valid_nodes).is_ok());

    let dup_shared = [
        AssemblyNode {
            node_id: "root",
            parent_node_id: None,
            depends_on: &[],
            status: "DECOMPOSED",
            shared_children: vec!["leaf", "leaf"],
            has_assembly_body: true,
        },
        AssemblyNode {
            node_id: "leaf",
            parent_node_id: None,
            depends_on: &[],
            status: "VERIFIED",
            shared_children: vec![],
            has_assembly_body: true,
        },
    ];
    assert!(validate_assembly_graph(&dup_shared).is_err());

    let missing_parent = [AssemblyNode {
        node_id: "orphan",
        parent_node_id: Some("ghost"),
        depends_on: &[],
        status: "VERIFIED",
        shared_children: vec![],
        has_assembly_body: true,
    }];
    assert!(validate_assembly_graph(&missing_parent).is_err());
}

#[test]
fn canonical_protocol_identifier_rejects_traversal_and_leading_punctuation() {
    let (delivery, expected) = accepted_source();
    assert!(verify_source(&delivery, &expected).is_ok());

    // Colon-scoped protocol identifiers remain valid.
    let mut colon_delivery = delivery.clone();
    colon_delivery.project_id = "proj:lean4".into();
    colon_delivery.work_id = "work:1.0".into();
    colon_delivery.delivery_id = "del:001".into();
    let mut colon_expected = expected.clone();
    colon_expected.project_id = "proj:lean4".into();
    colon_expected.delivery_id = "del:001".into();
    assert!(verify_source(&colon_delivery, &colon_expected).is_ok());

    // Traversal substrings (`..`) and leading non-alphanumeric chars must be rejected.
    for bad_id in [
        "..", ".", "a..b", "..escape", ".hidden", "-flag", "_lead", ":lead",
    ] {
        let mut bad_delivery = delivery.clone();
        bad_delivery.project_id = bad_id.into();
        let mut bad_expected = expected.clone();
        bad_expected.project_id = bad_id.into();
        assert!(
            verify_source(&bad_delivery, &bad_expected).is_err(),
            "expected verify_source to reject non-canonical project_id: {bad_id:?}"
        );

        let bad_leaf = build_leaf_draft(&LeafDraftInput {
            project_id: "alpha".into(),
            work_id: bad_id.into(),
            work_version: 1,
            lease_epoch: 1,
            request_id: "req-id-check".into(),
            frozen_statement: "theorem t : True".into(),
            imports: vec!["Init".into()],
            proof_body: "by trivial".into(),
            source: None,
        });
        assert!(
            bad_leaf.is_err(),
            "expected build_leaf_draft to reject non-canonical work_id: {bad_id:?}"
        );
    }
}
