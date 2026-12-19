//! Offline adapter: one planning input on stdin, one PM delivery request on stdout.
mod pm;
use bench_lean4::{
    assembly::{assemblable_set, AssemblyNode},
    skeleton::{expand_skeleton, visible_lean_source},
};
use pm::{digest, Input, Kind};
use serde_json::{json, Value};
use std::io::{self, Read};
use std::process::ExitCode;

fn plan(input: Input) -> Result<Value, String> {
    input.validate()?;
    let w = &input.work;
    let spec = serde_json::to_vec(&w.spec).map_err(|e| e.to_string())?;
    let mut draft = json!({
        "schema_version":1, "project_id":w.project_id, "work_id":w.work_id,
        "manifest_version":w.manifest_version, "work_version":w.work_version,
        "kind":input.kind, "spec":w.spec, "source":w.source, "children":[],
    });
    match input.kind {
        Kind::LeafProof => {
            let visible = visible_lean_source(&input.body).map_err(|e| format!("{e:?}"))?;
            if visible.trim().is_empty()
                || visible
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|word| matches!(word, "sorry" | "admit"))
            {
                return Err("leaf_proof requires a candidate without holes".into());
            }
            draft["proof_body"] = json!(input.body);
        }
        Kind::Decomposition => {
            let expanded = expand_skeleton(&input.body, "chore", &w.spec.imports, "goal")
                .map_err(|e| format!("{e:?}"))?;
            let mut graph = vec![AssemblyNode {
                node_id: "root",
                status: "DECOMPOSED",
                parent_node_id: None,
                depends_on: &[],
                shared_children: vec![],
                has_assembly_body: true,
            }];
            let mut children = Vec::new();
            for child in &expanded.children {
                graph.push(AssemblyNode {
                    node_id: &child.node_id,
                    status: "OPEN",
                    parent_node_id: Some("root"),
                    depends_on: &child.depends_on,
                    shared_children: vec![],
                    has_assembly_body: false,
                });
                children.push(json!({"node_id":child.node_id,"status":"OPEN",
                    "hole_name":child.hole_name,"statement":child.statement,
                    "imports":child.imports,"depends_on":child.depends_on}));
            }
            if assemblable_set(&graph).contains("root") {
                return Err("an open subgoal must block assembly".into());
            }
            draft["children"] = json!(children);
            draft["glue"] = json!(expanded.glue);
        }
    }
    draft["plan_sha256"] = json!(digest(draft.to_string().as_bytes()));
    let content = draft.to_string();
    if content.len() > 65536 {
        return Err("proposal exceeds PM's 64 KiB delivery content limit".into());
    }
    Ok(
        json!({"work_version":w.work_version, "lease_epoch":input.lease.lease_epoch,
        "kind":input.kind, "request_id":input.request_id, "config_sha256":digest(&spec),
        "input_fingerprint":format!("sha256:{}",w.source.content_sha256),
        "evidence_level":"proposal","content":content}),
    )
}

fn run() -> Result<Value, String> {
    const LIMIT: u64 = 2 * 1024 * 1024;
    let mut bytes = Vec::new();
    io::stdin()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("planning input exceeds 2 MiB".into());
    }
    plan(serde_json::from_slice(&bytes).map_err(|e| format!("invalid planning input: {e}"))?)
}

fn main() -> ExitCode {
    match run() {
        Ok(delivery) => {
            println!("{delivery}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
