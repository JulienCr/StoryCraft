//! Wire format of a model answer. Untrusted: it only becomes a proposal through `validate`.
//! No offsets and no tool calls exist in the schema, and unknown fields are refused.

use serde::{Deserialize, Serialize};

use crate::provider::ProviderError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireResponse {
    pub proposals: Vec<WireProposal>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireProposal {
    pub kind: WireKind,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub expected_text: Option<String>,
    #[serde(default)]
    pub replacement: Option<String>,
    pub rationale: String,
    pub statement: Statement,
    pub citations: Vec<WireCitation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireKind {
    Rewrite,
    Analysis,
}

/// AI-003: how the model labels what it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Statement {
    Fact,
    Suggestion,
    Hypothesis,
    Appreciation,
    Uncertainty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireCitation {
    pub span: String,
    pub quote: String,
}

impl WireResponse {
    pub fn parse(text: &str) -> Result<Self, ProviderError> {
        serde_json::from_str(text).map_err(|e| ProviderError::MalformedOutput(e.to_string()))
    }

    pub fn from_value(value: serde_json::Value) -> Result<Self, ProviderError> {
        serde_json::from_value(value).map_err(|e| ProviderError::MalformedOutput(e.to_string()))
    }
}
