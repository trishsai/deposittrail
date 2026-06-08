//! Chargeback casebook. Owner: package D.

use super::{EvidenceRow, ImportSource, IsoDate, Money, RecordRef, SourceRef};

dto! {
    #[derive(Copy, PartialEq, Eq)]
    pub enum ChargebackStatus { NeedsResponse, UnderReview, Won, Lost, Unknown }

    #[derive(Copy, PartialEq, Eq, Hash)]
    pub enum EvidenceKind {
        Order, Invoice, Receipt, DeliveryProof, CustomerMessage, PaymentRecord,
        ProcessorNotice, Other,
    }

    #[ts(optional_fields = nullable)]
    pub struct ChargebacksListReq { pub business_id: i64, pub status: Option<ChargebackStatus> }

    pub struct ChargebackSummary {
        pub r#ref: RecordRef,
        pub processor_name: String,
        pub amount: Money,
        pub fee: Money,
        pub opened_on: IsoDate,
        /// Only when the imported records state a deadline.
        pub due_on: Option<IsoDate>,
        pub days_left: Option<i64>,
        pub reason: Option<String>,
        pub status: ChargebackStatus,
        pub evidence_present: i64,
        pub evidence_required: i64,
        pub completion_ppm: i64,
    }

    pub struct EvidenceItem {
        /// `null` for evidence found automatically from imported records.
        pub id: Option<i64>,
        pub title: String,
        pub r#ref: Option<RecordRef>,
        pub file_id: Option<i64>,
        pub note: Option<String>,
        pub attached_at: Option<String>,
        pub sources: Vec<SourceRef>,
    }

    pub struct EvidenceSlot {
        pub kind: EvidenceKind,
        pub label: String,
        pub required: bool,
        pub present: bool,
        pub items: Vec<EvidenceItem>,
    }

    pub struct ChargebackDetail {
        pub summary: ChargebackSummary,
        pub checklist: Vec<EvidenceSlot>,
        pub related: Vec<EvidenceRow>,
        pub sources: Vec<SourceRef>,
        pub disclaimer: String,
    }

    /// Attach an existing record (`ref`) or a file (`source`).
    #[ts(optional_fields = nullable)]
    pub struct EvidenceAttachReq {
        pub business_id: i64,
        pub chargeback_id: i64,
        pub kind: EvidenceKind,
        pub title: String,
        pub r#ref: Option<RecordRef>,
        pub source: Option<ImportSource>,
        pub note: Option<String>,
    }

    pub struct EvidenceDetachReq { pub business_id: i64, pub evidence_id: i64 }

    #[ts(optional_fields = nullable)]
    pub struct PacketExportReq {
        pub business_id: i64,
        pub chargeback_id: i64,
        pub dest_path: Option<String>,
    }
}
