//! Lean planning primitives. Expansion never authorizes a proof.
pub mod assembly;
pub mod planning;
pub mod sha256;
pub mod skeleton;

#[derive(Debug, PartialEq, Eq)]
pub enum DomainError {
    BadRequest(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChildNodeSpec {
    pub node_id: String,
    pub hole_name: Option<String>,
    pub statement: String,
    pub imports: Vec<String>,
    pub depends_on: Vec<String>,
    pub difficulty: String,
    pub min_tier: Option<String>,
    pub preferred_tier: Option<String>,
    pub hypothesis_changes: Vec<String>,
    pub planner_guidance: String,
}
