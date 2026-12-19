//! Typed projections of the PM v4 GET-work, claim and GET-delivery responses.
//! Host owns authorization, time, lease validity and idempotency.
use bench_lean4::skeleton::{check_scoped_fragment, validate_module_names, visible_lean_source};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub imports: Vec<String>,
    statement: String,
    assumptions: Vec<String>,
}

impl Spec {
    pub fn context(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.statement.as_str()).chain(self.assumptions.iter().map(String::as_str))
    }
}

#[derive(Deserialize, Serialize, PartialEq)]
pub struct Source {
    project_id: String,
    work_id: String,
    delivery_id: String,
    version: i64,
    pub content_sha256: String,
    evidence_level: String,
    verification_status: String,
    review_status: String,
    reviewer_id: String,
}

#[derive(Deserialize)]
pub struct Work {
    pub project_id: String,
    pub work_id: String,
    pub work_version: i64,
    pub manifest_version: String,
    bench_id: String,
    manifest: Value,
    kind: String,
    status: String,
    verification_status: String,
    lease_epoch: i64,
    holder_id: Option<String>,
    expires_at: Option<String>,
    pub spec: Spec,
    pub source: Source,
}

#[derive(Deserialize)]
pub struct Lease {
    project_id: String,
    work_id: String,
    work_version: i64,
    bench_id: String,
    manifest_version: String,
    holder_id: String,
    pub lease_epoch: i64,
    expires_at: String,
}

#[derive(Deserialize)]
pub struct Delivery {
    #[serde(flatten)]
    source: Source,
    bench_id: String,
    manifest_version: String,
    kind: String,
    author_id: String,
    review_note: String,
    content: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    LeafProof,
    Decomposition,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub work: Work,
    pub lease: Lease,
    delivery: Delivery,
    pub kind: Kind,
    pub request_id: String,
    pub body: String,
}

fn id(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && !matches!(s, "." | "..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b))
}

pub fn fragment(s: &str, label: &str) -> Result<(), String> {
    if s.contains('\0') {
        return Err(format!("NUL in {label}"));
    }
    let visible = visible_lean_source(s).map_err(|e| format!("{label}: {e:?}"))?;
    if visible.trim().is_empty() {
        return Err(format!("{label} requires Lean text outside comments"));
    }
    check_scoped_fragment(s, label, false).map_err(|e| format!("{e:?}"))
}

impl Input {
    pub fn validate(&self) -> Result<(), String> {
        let (w, l, d) = (&self.work, &self.lease, &self.delivery);
        let manifest: Value =
            serde_json::from_str(include_str!("../../../bench.json")).map_err(|e| e.to_string())?;
        if w.kind != "theorem_node"
            || w.verification_status != "unverified"
            || w.bench_id != manifest["bench_id"]
            || w.manifest_version != manifest["version"]
            || w.manifest != manifest
        {
            return Err(
                "work must use the pinned Lean theorem_node manifest and be unverified".into(),
            );
        }
        if !id(&self.request_id) || !id(&w.project_id) || !id(&w.work_id) {
            return Err("invalid project_id, work_id or request_id".into());
        }
        if l.project_id != w.project_id
            || l.work_id != w.work_id
            || l.bench_id != w.bench_id
            || l.manifest_version != w.manifest_version
            || l.work_version != w.work_version
            || l.work_version <= 0
            || l.lease_epoch <= 0
            || l.holder_id.trim().is_empty()
            || l.expires_at.trim().is_empty()
        {
            return Err("lease does not match project, work or pinned version".into());
        }
        // Either the work snapshot immediately before the claim, or one
        // re-read with this exact lease. Expiry at submit is checked by PM.
        let matches = match w.status.as_str() {
            "OPEN" => {
                w.holder_id.is_none()
                    && w.expires_at.is_none()
                    && w.lease_epoch.checked_add(1) == Some(l.lease_epoch)
            }
            "LEASED" => {
                w.holder_id.as_deref() == Some(&l.holder_id)
                    && w.expires_at.as_deref() == Some(&l.expires_at)
                    && w.lease_epoch == l.lease_epoch
            }
            _ => false,
        };
        if !matches {
            return Err("work status, holder or lease_epoch differs from claim".into());
        }
        let source = &w.source;
        if source.project_id != w.project_id
            || source.work_id == w.work_id
            || !id(&source.work_id)
            || !id(&source.delivery_id)
            || source.version <= 0
            || d.bench_id != "parity-725"
            || d.kind != "probe_report"
            || d.manifest_version != "0.1.0"
            || d.source != *source
        {
            return Err("work.source differs from the pinned project, delivery, version, review or content_sha256".into());
        }
        if source.review_status != "accepted"
            || source.verification_status != "unverified"
            || source.reviewer_id.trim().is_empty()
            || d.author_id.trim().is_empty()
            || d.author_id == source.reviewer_id
            || d.review_note.trim().is_empty()
            || !id(&source.evidence_level)
        {
            return Err(
                "source must be an accepted report with independent review and original evidence"
                    .into(),
            );
        }
        if d.content.trim().is_empty()
            || d.content.len() > 65536
            || digest(d.content.as_bytes()) != source.content_sha256
        {
            return Err("delivery content_sha256 does not match original UTF-8 bytes".into());
        }
        fragment(&w.spec.statement, "statement")?;
        for assumption in &w.spec.assumptions {
            fragment(assumption, "assumption")?;
        }
        let modules = validate_module_names(&w.spec.imports).map_err(|e| format!("{e:?}"))?;
        if modules.len() != w.spec.imports.len() {
            return Err("duplicate imports in spec".into());
        }
        fragment(&self.body, "body")
    }
}
