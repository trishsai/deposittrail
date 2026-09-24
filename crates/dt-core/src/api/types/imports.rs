//! Import and PDF review.

use super::{DateOrder, IsoDate, Money, NumberStyle, PageReq, RecordRef, Region, SourceRef};

dto! {
    #[derive(Copy, PartialEq, Eq, Hash)]
    pub enum SourceKind {
        BankCsv, CardCsv, SquareTransactions, SquareTransfers, SquareItems, StripeBalance,
        StripePayouts, StripeRefunds, StripeDisputes, StripePayments, Invoices, CustomerPayments, VendorBills,
        VendorBillLines, VendorCredits, PurchaseOrders, Receiving, Products, Inventory, Recipes,
        PdfInvoice, PdfStatement, PdfContract, Generic, Unknown,
    }

    #[serde(tag = "kind")]
    pub enum ImportSource {
        Path { path: String },
        Bytes { name: String, data_base64: String },
    }

    #[ts(optional_fields = nullable)]
    pub struct ImportInspectReq {
        pub business_id: i64,
        pub source: ImportSource,
        /// The type the owner chose, when detection was wrong.
        pub source_kind: Option<SourceKind>,
        /// Settings the owner corrected, such as the header row.
        pub options: Option<ParseOptions>,
    }

    #[derive(Default)]
    #[ts(optional_fields = nullable)]
    pub struct ParseOptions {
        pub delimiter: Option<String>,
        pub encoding: Option<String>,
        /// 1-based; 0 means the file has no header row.
        pub header_row: Option<u32>,
        pub date_order: Option<DateOrder>,
        pub number_style: Option<NumberStyle>,
        pub timezone: Option<String>,
        pub account_id: Option<i64>,
        pub processor_id: Option<i64>,
        /// Name for a new account when `account_id` is absent.
        pub account_name: Option<String>,
        pub negate_amounts: Option<bool>,
        pub sheet: Option<String>,
    }

    pub struct ColumnAlternative { pub column: String, pub confidence_ppm: i64 }

    pub struct FieldMapping {
        pub field: String,
        pub label: String,
        pub help: String,
        pub required: bool,
        pub column: Option<String>,
        pub confidence_ppm: i64,
        pub alternatives: Vec<ColumnAlternative>,
    }

    pub struct ImportWarning { pub code: String, pub message: String, pub row_number: Option<i64> }

    pub struct DuplicateFile {
        pub file_id: i64,
        pub file_name: String,
        pub imported_at: String,
        pub batch_id: Option<i64>,
    }

    pub struct Inspection {
        /// Token for the staged file; pass to preview and commit.
        pub inspection_id: String,
        pub file_name: String,
        pub sha256: String,
        pub size_bytes: i64,
        pub detected: SourceKind,
        pub confidence_ppm: i64,
        pub reasons: Vec<String>,
        pub encoding: Option<String>,
        pub delimiter: Option<String>,
        pub header_row: Option<u32>,
        pub columns: Vec<String>,
        pub preview_rows: Vec<Vec<String>>,
        pub total_rows: i64,
        pub mapping: Vec<FieldMapping>,
        pub options: ParseOptions,
        pub warnings: Vec<ImportWarning>,
        pub duplicate_of: Option<DuplicateFile>,
        pub template_id: Option<i64>,
        pub page_count: Option<u32>,
    }

    #[ts(optional_fields = nullable)]
    pub struct ColumnAssignment { pub field: String, pub column: Option<String> }

    #[ts(optional_fields = nullable)]
    pub struct ImportPlanReq {
        pub business_id: i64,
        pub inspection_id: String,
        pub source_kind: SourceKind,
        pub mapping: Vec<ColumnAssignment>,
        pub options: ParseOptions,
        /// Preview only: how many rows to return (default 100).
        pub limit: Option<u32>,
        /// Commit only: save this mapping as a reusable template.
        pub save_template_name: Option<String>,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum RowOutcome { Accepted, Rejected, NeedsReview, Duplicate, Skipped }

    pub struct RowReason { pub code: String, pub message: String, pub field: Option<String> }

    pub struct ImportCounts {
        pub total: i64,
        pub accepted: i64,
        pub rejected: i64,
        pub needs_review: i64,
        pub duplicate: i64,
        pub skipped: i64,
    }

    pub struct FieldValue { pub field: String, pub value: String }

    pub struct PreviewRow {
        pub row_number: i64,
        pub raw: Vec<String>,
        pub normalized: Vec<FieldValue>,
        pub outcome: RowOutcome,
        pub reasons: Vec<RowReason>,
    }

    pub struct ImportPreview {
        pub counts: ImportCounts,
        pub rows: Vec<PreviewRow>,
        pub warnings: Vec<ImportWarning>,
    }

    /// Result of the `import_commit` job.
    pub struct ImportSummary { pub batch_id: i64, pub file_id: i64, pub counts: ImportCounts }

    #[derive(Copy, PartialEq, Eq)]
    pub enum BatchStatus { Preview, Committed, Undone, Failed }

    pub struct ImportBatch {
        pub batch_id: i64,
        pub file_id: i64,
        pub file_name: String,
        pub source_kind: SourceKind,
        pub status: BatchStatus,
        pub counts: ImportCounts,
        pub committed_at: Option<String>,
        pub undone_at: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct ImportGetReq {
        pub business_id: i64,
        pub batch_id: i64,
        pub outcome: Option<RowOutcome>,
        pub search: Option<String>,
        pub page: Option<PageReq>,
        /// Start a few rows before this source row, to open a file where a figure points.
        pub from_source_row: Option<i64>,
    }

    pub struct ImportRow {
        pub source: SourceRef,
        /// Original cell text, in column order.
        pub raw: Vec<FieldValue>,
        pub outcome: RowOutcome,
        pub reasons: Vec<RowReason>,
        pub record: Option<RecordRef>,
        /// The owner's decision about this row, if one is in force. `raw` stays the file's own.
        pub correction: Option<RowCorrection>,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum RowAction { Accept, Skip, Fix }

    pub struct RowCorrection {
        pub id: i64,
        pub action: RowAction,
        /// The corrected value of each column that was changed.
        pub values: Vec<FieldValue>,
        pub actor: String,
        pub at: String,
    }

    #[ts(optional_fields = nullable)]
    pub struct RowResolveReq {
        pub business_id: i64,
        /// Rows to decide on; `fix` takes exactly one.
        pub source_row_ids: Vec<i64>,
        pub action: RowAction,
        /// For `fix`: column name and corrected text, for the columns that change. A column
        /// the row lacks is named as the file's header names it.
        pub values: Option<Vec<FieldValue>>,
    }

    pub struct RowResolution {
        pub source_row_id: i64,
        /// False when the row could not take that decision; `reasons` says why and nothing
        /// changed.
        pub applied: bool,
        pub outcome: RowOutcome,
        pub reasons: Vec<RowReason>,
        pub record: Option<RecordRef>,
        pub correction_id: Option<i64>,
    }

    pub struct RowResolveResult { pub rows: Vec<RowResolution>, pub applied: i64, pub refused: i64 }

    pub struct RowUndoReq { pub business_id: i64, pub correction_ids: Vec<i64> }

    pub struct RowUndoResult { pub undone: i64, pub removed_records: i64 }

    pub struct ImportDetail {
        pub batch: ImportBatch,
        /// The file's column names, in order. A short row lacks the last ones.
        pub columns: Vec<String>,
        pub rows: Vec<ImportRow>,
        pub total_count: i64,
        pub next_cursor: Option<String>,
    }

    pub struct ImportRowReq { pub business_id: i64, pub source_row_id: i64 }

    pub struct ImportRowDetail { pub batch: ImportBatch, pub row: ImportRow }

    pub struct ImportUndoReq { pub business_id: i64, pub batch_id: i64 }

    pub struct ImportUndoResult { pub batch_id: i64, pub removed_records: i64 }

    #[ts(optional_fields = nullable)]
    pub struct TemplateInput {
        pub id: Option<i64>,
        pub name: String,
        pub source_kind: SourceKind,
        pub header_signature: Option<String>,
        pub mapping: Vec<ColumnAssignment>,
        pub options: ParseOptions,
    }

    pub struct TemplateSaveReq { pub business_id: i64, pub template: TemplateInput }

    pub struct ImportTemplate {
        pub id: i64,
        pub name: String,
        pub source_kind: SourceKind,
        pub header_signature: Option<String>,
        pub mapping: Vec<ColumnAssignment>,
        pub options: ParseOptions,
        pub builtin: bool,
    }

    pub struct PdfPageReq { pub business_id: i64, pub file_id: i64, pub page: u32 }

    #[derive(Copy, PartialEq, Eq)]
    pub enum TextMethod { Text, Ocr }

    pub struct PdfPage {
        pub file_id: i64,
        pub page: u32,
        pub page_count: u32,
        /// Page size in points, the space `Region` uses.
        pub width: f32,
        pub height: f32,
        /// Relative to the data directory; turn into a URL with `fileUrl()` in the client.
        pub image_path: String,
        pub method: TextMethod,
    }

    pub struct PdfFieldsReq { pub business_id: i64, pub file_id: i64 }

    #[derive(Copy, PartialEq, Eq)]
    pub enum FieldStatus { Unconfirmed, Confirmed, Corrected, Rejected }

    pub struct PdfField {
        pub id: i64,
        pub file_id: i64,
        pub field: String,
        pub label: String,
        pub raw_text: String,
        pub value: String,
        pub money: Option<Money>,
        pub date: Option<IsoDate>,
        pub page: u32,
        pub region: Option<Region>,
        pub confidence_ppm: i64,
        pub method: TextMethod,
        pub status: FieldStatus,
        /// What depends on this value, for example "bill due date".
        pub affects: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct PdfConfirmReq {
        pub business_id: i64,
        pub field_id: i64,
        /// Absent confirms the extracted value; present corrects it.
        pub value: Option<String>,
        /// Mark the extraction as wrong and unused.
        pub reject: Option<bool>,
    }
}
