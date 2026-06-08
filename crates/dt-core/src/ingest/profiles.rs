//! Target fields and header synonyms for each source kind (Square, Stripe, bank, ...).
//! Owner: package A.

use crate::api::types::SourceKind;

pub struct TargetField {
    pub name: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub required: bool,
    /// Header spellings seen in real exports, lower case.
    pub synonyms: &'static [&'static str],
}

/// The fields a source kind maps to. Empty until the package fills it in.
pub fn fields(_kind: SourceKind) -> &'static [TargetField] {
    &[]
}
