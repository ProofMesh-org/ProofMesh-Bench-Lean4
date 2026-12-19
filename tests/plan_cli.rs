use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn sample() -> Value {
    serde_json::from_str(include_str!("../examples/plan.json")).unwrap()
}

fn invoke(request: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lean-plan"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn reject(request: &Value, field: &str) {
    let output = invoke(request);
    assert_eq!(output.status.code(), Some(1), "{field}");
    assert!(output.stdout.is_empty(), "{field}");
    assert!(!output.stderr.is_empty(), "{field}");
}

fn candidate(request: &Value) -> (Value, Value) {
    let out = invoke(request);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(invoke(request).stdout, out.stdout);
    let submission: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(submission.as_object().unwrap().len(), 8);
    assert_eq!(submission["kind"], request["kind"]);
    assert_eq!(submission["request_id"], request["request_id"]);
    assert_eq!(submission["work_version"], request["work"]["work_version"]);
    assert_eq!(submission["lease_epoch"], request["lease"]["lease_epoch"]);
    assert_eq!(submission["evidence_level"], "proposal");
    assert_eq!(
        submission["input_fingerprint"],
        format!(
            "sha256:{}",
            request["delivery"]["content_sha256"].as_str().unwrap()
        )
    );
    let mut plan: Value = serde_json::from_str(submission["content"].as_str().unwrap()).unwrap();
    assert_eq!(plan["source"], request["work"]["source"]);
    assert_eq!(plan["source"]["evidence_level"], "numerical");
    assert_eq!(plan["spec"], request["work"]["spec"]);
    assert!(plan.get("verdict").is_none());
    let digest = plan.as_object_mut().unwrap().remove("plan_sha256").unwrap();
    assert_eq!(digest, format!("{:x}", Sha256::digest(plan.to_string())));
    plan["plan_sha256"] = digest;
    (submission, plan)
}

#[test]
fn frozen_decomposition_and_preclaim_snapshot_agree() {
    let mut input = sample();
    let (submission, plan) = candidate(&input);
    assert_eq!(
        submission["config_sha256"],
        "e516fa4e926213ffbf3eb0fcd7065999a92ae282889646431e8a89d6d3c97a5a"
    );
    assert_eq!(plan["children"].as_array().unwrap().len(), 2);
    for child in plan["children"].as_array().unwrap() {
        assert_eq!(child["status"], "OPEN");
        assert_eq!(child["imports"], plan["spec"]["imports"]);
        assert!(plan["glue"]
            .as_str()
            .unwrap()
            .contains(child["node_id"].as_str().unwrap()));
    }
    assert!(!plan["glue"].as_str().unwrap().contains("sorry"));
    input["work"]["status"] = json!("OPEN");
    input["work"]["holder_id"] = Value::Null;
    input["work"]["expires_at"] = Value::Null;
    input["work"]["lease_epoch"] = json!(0);
    assert_eq!(candidate(&input).0, submission);
}

#[test]
fn leaf_and_explicit_assumptions_are_frozen_independently_of_report_text() {
    let mut input = sample();
    input["work"]["spec"] = json!({"statement":"True","assumptions":[],"imports":["Init"]});
    input["kind"] = json!("leaf_proof");
    input["body"] = json!("by trivial");
    let (submission, plan) = candidate(&input);
    assert_eq!(plan["children"], json!([]));
    assert_eq!(plan["proof_body"], "by trivial");
    assert!(plan.get("glue").is_none());
    input["work"]["spec"]["assumptions"] = json!(["h : True"]);
    let (next, changed) = candidate(&input);
    assert_ne!(next["config_sha256"], submission["config_sha256"]);
    assert_ne!(changed["plan_sha256"], plan["plan_sha256"]);
    input["body"] = json!("by exact h");
    assert_ne!(changed["plan_sha256"], candidate(&input).1["plan_sha256"]);
    input["body"] = json!("by sorry");
    reject(&input, "leaf hole");
}

#[test]
fn check_reference_against_delivery_and_original_bytes() {
    for (path, bad) in [
        ("/work/source", Value::Null),
        ("/delivery/project_id", json!("beta")),
        ("/delivery/work_id", json!("another")),
        ("/delivery/version", json!(2)),
        ("/delivery/delivery_id", json!("other")),
        ("/delivery/manifest_version", json!("0.2.0")),
        ("/delivery/bench_id", json!("another")),
        ("/delivery/kind", json!("other")),
        ("/delivery/content_sha256", json!("a".repeat(64))),
        ("/delivery/reviewer_id", json!("other")),
        ("/delivery/author_id", json!("Plan")),
        ("/delivery/review_note", json!("")),
        ("/delivery/evidence_level", json!("another")),
        ("/delivery/verification_status", json!("verified")),
    ] {
        let mut input = sample();
        *input.pointer_mut(path).unwrap() = bad;
        reject(&input, path);
    }
    let mut input = sample();
    input["work"]["source"]["review_status"] = json!("pending");
    input["delivery"]["review_status"] = json!("pending");
    reject(&input, "unaccepted");
    let mut input = sample();
    input["delivery"]["project_id"] = json!("beta");
    input["work"]["source"]["project_id"] = json!("beta");
    reject(&input, "cross-project");
    let mut input = sample();
    let content = input["delivery"]["content"]
        .as_str()
        .unwrap()
        .strip_suffix('\n')
        .unwrap()
        .to_owned();
    input["delivery"]["content"] = json!(content);
    reject(&input, "missing final LF");
}

#[test]
fn no_draft_for_stale_or_incomplete_inputs() {
    for (path, bad) in [
        ("/work/status", json!("SUBMITTED")),
        ("/work/spec/statement", json!(" ")),
        ("/work/spec/assumptions", json!([""])),
        ("/work/spec/imports", json!(["bad/name"])),
        ("/work/manifest/display_name", json!("modified")),
        ("/work/work_version", json!(2)),
        ("/lease/lease_epoch", json!(2)),
        ("/lease/holder_id", json!("another")),
        ("/lease/expires_at", json!("different")),
        ("/lease/work_id", json!("other")),
        ("/lease/manifest_version", json!("0.2.0")),
        ("/request_id", json!("..")),
        ("/body", json!("by trivial")),
    ] {
        let mut input = sample();
        *input.pointer_mut(path).unwrap() = bad;
        reject(&input, path);
    }
    for field in ["statement", "imports", "assumptions"] {
        let mut input = sample();
        input["work"]["spec"].as_object_mut().unwrap().remove(field);
        reject(&input, field);
    }
    let mut input = sample();
    input["kind"] = json!("leaf_proof");
    input["body"] = json!(format!("by trivial -- {}", "x".repeat(65536)));
    reject(&input, "64 KiB");
}

#[test]
fn each_frozen_fragment_needs_text_outside_comments() {
    let mut input = sample();
    for comment in [
        "-- later",
        "/- later -/",
        " /- nested /- note -/ -/\n-- later",
    ] {
        input["work"]["spec"]["statement"] = json!(comment);
        reject(&input, "comment-only statement");
        input["work"]["spec"]["statement"] = json!("True -- note");
        input["work"]["spec"]["assumptions"] = json!(["h : True", comment]);
        reject(&input, "comment-only assumption");
        input["work"]["spec"]["assumptions"] = json!([]);
    }
    for assumptions in [json!([]), json!(["/- note -/ h : True"])] {
        input["work"]["spec"]["assumptions"] = assumptions;
        assert_eq!(candidate(&input).1["spec"], input["work"]["spec"]);
    }
}

#[test]
fn reject_unregistered_holes_in_leaf_and_glue() {
    let mut input = sample();
    for kind in ["leaf_proof", "decomposition"] {
        input["kind"] = json!(kind);
        let hole = if kind == "decomposition" {
            "  have h : True := by sorry\n"
        } else {
            ""
        };
        for tail in [
            "admit",
            "sorry",
            r#"have s := "--"; sorry"#,
            r#"have s := "/-"; admit -- -/"#,
            r#"have s := "\"--"; sorry"#,
            r##"have s := r#"a"--"#; admit"##,
            "have «--» := True; sorry",
            "have c := '\"'; admit",
            "have s := \"unterminated",
            "have s := s!\"{sorry}\"",
        ] {
            input["body"] = json!(format!("by\n{hole}  {tail}"));
            reject(&input, tail);
        }
    }
}

#[test]
fn preserve_literals_and_identifiers_without_matching_fake_holes() {
    let mut input = sample();
    let prelude = r##"by
  /- sorry /- " -/ admit -/
  have s := "have fake : True := sorry"
  have t := r#"sorry " /- admit --"#
  have c := '"'
  have sorry' := True
  have «admit» := True
  have not_sorry := "--" -- admit"##;
    input["kind"] = json!("leaf_proof");
    input["body"] = json!(format!("{prelude}\n  trivial"));
    assert_eq!(candidate(&input).1["proof_body"], input["body"]);
    input["kind"] = json!("decomposition");
    let prop = r#""--" = "sorry""#;
    input["body"] = json!(format!(
        "{prelude}\n  have h : {prop} := by sorry\n  exact h"
    ));
    let plan = candidate(&input).1;
    assert_eq!(plan["children"].as_array().unwrap().len(), 1);
    assert_eq!(plan["children"][0]["statement"], prop);
    assert_eq!(
        plan["glue"],
        format!("{prelude}\n  have h : {prop} := by exact goal_1\n  exact h")
    );
}

#[test]
fn reject_child_name_capture_in_the_skeleton_or_frozen_context() {
    let mut input = sample();
    input["work"]["spec"]["statement"] = json!("1 = 1");
    for first in [
        "have goal_2 : True := by sorry",
        "have «goal_2» : True := by trivial\n  have h : True := by sorry",
    ] {
        input["body"] = json!(format!(
            "by\n  {first}\n  have g : 1 = 1 := by sorry\n  exact g"
        ));
        reject(&input, first);
        assert!(String::from_utf8_lossy(&invoke(&input).stderr).contains("goal_2"));
    }
    for (key, conflict) in [
        ("statement", json!("goal_1 = goal_1")),
        ("assumptions", json!(["goal_2 : True"])),
        ("assumptions", json!(["«goal_1» : True"])),
        ("imports", json!(["Init.goal_1"])),
    ] {
        let mut input = sample();
        input["work"]["spec"][key] = conflict;
        reject(&input, key);
    }
}

#[test]
fn similar_unused_and_non_code_names_keep_replay_stable() {
    let mut input = sample();
    input["work"]["spec"]["assumptions"] =
        json!(["goal_10 : True", "goal_2' : True", "goal_3 : True"]);
    input["body"] = json!(format!(
        "{}\n  -- goal_1 and «goal_2»",
        input["body"]
            .as_str()
            .unwrap()
            .replacen("by\n", "by\n  let s := \"goal_2\"\n", 1)
    ));
    let plan = candidate(&input).1;
    assert_eq!(plan["children"][0]["node_id"], "goal_1");
    assert_eq!(plan["children"][1]["node_id"], "goal_2");
}
