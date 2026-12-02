// SPDX-License-Identifier: MIT
//! Draft evidence transport types; wire format and validation await P0/P1.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceKind {
    Documentation,
    OpenApi,
    CppImplementation,
    CloudRuntime,
    LocalRuntime,
    Sdk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Request,
    Response,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FactState<T> {
    Present(T),
    ExplicitlyAbsent { justification: String },
    Unknown { reason: String },
    NotApplicable,
}

/// Draft identity components, not yet a stable wire format or validated ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactKey {
    pub entity: String,
    pub aspect: String,
    pub direction: Direction,
    pub scope: String,
}

/// Opaque metadata strings until the P0 manifest format decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    pub source_id: String,
    pub source_kind: SourceKind,
    pub origin: String,
    pub revision: String,
    pub lineage: String,
    pub upstream_version_claim: Option<String>,
    pub location: String,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact<T> {
    pub key: FactKey,
    pub state: FactState<T>,
    pub provenance: Provenance,
}

#[cfg(test)]
mod tests {
    use super::FactState;

    #[test]
    fn unknown_and_explicit_absence_are_distinct() {
        let unknown = FactState::<bool>::Unknown {
            reason: "incomplete extraction".into(),
        };
        let absent = FactState::<bool>::ExplicitlyAbsent {
            justification: "explicit negation in source".into(),
        };
        assert_ne!(unknown, absent);
        assert_ne!(unknown, FactState::NotApplicable);
    }

    #[test]
    fn present_false_is_not_absence() {
        let present = FactState::Present(false);
        let absent = FactState::ExplicitlyAbsent {
            justification: "complete enumeration".into(),
        };
        assert_ne!(present, absent);
        assert_ne!(present, FactState::Present(true));
    }
}
