//! Machine-level consent (ADR-005 decision 6): which scopes may leave for which exact provider, model and endpoint.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::pack::Scope;

/// A grant is bound to the exact provider, model and endpoint: changing any of them asks again (AI-064).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProviderKey {
    pub provider_id: String,
    pub model: String,
    #[serde(default)]
    pub endpoint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct GrantRecord {
    key: ProviderKey,
    scopes: BTreeSet<Scope>,
}

/// The scopes granted per provider, for one project on one machine. Revocation takes effect on the next request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<GrantRecord>", into = "Vec<GrantRecord>")]
pub struct Grants {
    map: BTreeMap<ProviderKey, BTreeSet<Scope>>,
}

impl From<Vec<GrantRecord>> for Grants {
    fn from(records: Vec<GrantRecord>) -> Self {
        let mut grants = Self::default();
        for record in records {
            grants.grant(record.key, record.scopes);
        }
        grants
    }
}

impl From<Grants> for Vec<GrantRecord> {
    fn from(grants: Grants) -> Self {
        grants.map.into_iter().map(|(key, scopes)| GrantRecord { key, scopes }).collect()
    }
}

impl Grants {
    pub fn grant(&mut self, key: ProviderKey, scopes: impl IntoIterator<Item = Scope>) {
        self.map.entry(key).or_default().extend(scopes);
    }

    pub fn revoke(&mut self, key: &ProviderKey) {
        self.map.remove(key);
    }

    /// The scopes of `wanted` that are not granted for `key`, in scope order.
    pub fn missing(&self, key: &ProviderKey, wanted: &BTreeSet<Scope>) -> Vec<Scope> {
        let granted = self.map.get(key);
        wanted.iter().copied().filter(|s| !granted.is_some_and(|g| g.contains(s))).collect()
    }
}
