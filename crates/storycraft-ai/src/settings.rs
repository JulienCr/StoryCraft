//! Where AI settings live (ADR-005 decision 6, star 6). The project carries ONLY the ceiling and travels; every
//! provider setting and every grant belongs to the application, on the author's machine.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::audit::AuditPolicy;
use crate::consent::{Grants, ProviderKey};
use crate::pack::Scope;

/// What a project allows, whoever opens it. `Off` is the default of a new project and also stops local providers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiCeiling {
    #[default]
    Off,
    LocalOnly,
    Allowed,
}

/// The whole AI section of a project file. It has no room for a provider, a model, an endpoint, a key or a grant:
/// unknown fields are refused, so a file that carries one fails to load instead of being half-honoured.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectAiPolicy {
    #[serde(default)]
    pub ceiling: AiCeiling,
}

/// The author's chosen provider. Application level only; secrets stay in the OS keychain and are never modelled here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderSettings {
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub endpoint: Option<String>,
}

/// Application-level AI configuration, stored with the user's settings and never inside a project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppAiSettings {
    pub provider: ProviderSettings,
    pub audit: AuditPolicy,
    /// Grants per project on this machine: a copied or received project brings none of them.
    grants: BTreeMap<String, Grants>,
}

impl AppAiSettings {
    pub fn grants_for(&self, project_key: &str) -> Grants {
        self.grants.get(project_key).cloned().unwrap_or_default()
    }

    pub fn grant(&mut self, project_key: &str, key: ProviderKey, scopes: impl IntoIterator<Item = Scope>) {
        self.grants.entry(project_key.to_string()).or_default().grant(key, scopes);
    }

    pub fn revoke(&mut self, project_key: &str, key: &ProviderKey) {
        if let Some(grants) = self.grants.get_mut(project_key) {
            grants.revoke(key);
        }
    }
}
