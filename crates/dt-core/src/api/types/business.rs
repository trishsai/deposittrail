//! Business, settings, jobs, audit, portability and sample.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{IsoDate, RecordRef, Section};

dto! {
    pub struct Business {
        pub id: i64,
        pub name: String,
        pub currency: String,
        pub timezone: String,
        /// Fixed "today" (sample data); `null` means the system date in `timezone`.
        pub as_of_date: Option<IsoDate>,
        pub is_sample: bool,
        pub created_at: String,
        pub updated_at: String,
    }

    #[ts(optional_fields = nullable)]
    pub struct BusinessCreateReq {
        pub name: String,
        pub currency: String,
        pub timezone: String,
        pub as_of_date: Option<IsoDate>,
    }

    #[ts(optional_fields = nullable)]
    pub struct BusinessUpdateReq {
        pub business_id: i64,
        pub name: Option<String>,
        pub timezone: Option<String>,
        /// Empty string clears the fixed date.
        pub as_of_date: Option<String>,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum AccountKind { Checking, Savings, CreditCard, Processor, Cash, Loan }

    pub struct Account {
        pub id: i64,
        pub name: String,
        pub kind: AccountKind,
        pub institution: Option<String>,
        pub last4: Option<String>,
        pub currency: String,
        pub location_id: Option<i64>,
        pub is_active: bool,
    }

    pub struct Location { pub id: i64, pub name: String }

    pub struct ProcessorInfo { pub id: i64, pub key: String, pub name: String }

    pub struct RecordCount { pub label: String, pub count: i64 }

    /// Which kinds of data exist, so screens can explain what to import.
    pub struct DataPresence {
        pub bank: bool,
        pub sales: bool,
        pub processor: bool,
        pub invoices: bool,
        pub bills: bool,
        pub inventory: bool,
    }

    pub struct BusinessDetail {
        pub business: Business,
        pub accounts: Vec<Account>,
        pub locations: Vec<Location>,
        pub processors: Vec<ProcessorInfo>,
        pub counts: Vec<RecordCount>,
        pub data: DataPresence,
    }

    pub struct DeleteBusinessReq {
        pub business_id: i64,
        /// Must equal the business name exactly.
        pub confirm_name: String,
    }

    #[ts(optional_fields = nullable)]
    pub struct ExportBusinessReq { pub business_id: i64, pub dest_path: Option<String> }

    #[ts(optional_fields = nullable)]
    pub struct BackupCreateReq {
        pub passphrase: String,
        pub dest_path: Option<String>,
        /// Must be `true` to write a backup without a passphrase (`passphrase` empty).
        pub unencrypted: Option<bool>,
    }

    pub struct BackupReadReq { pub path: String, pub passphrase: String }

    pub struct BackupInfo {
        pub created_at: String,
        pub app_version: String,
        pub schema_version: i64,
        pub businesses: Vec<String>,
        pub encrypted: bool,
        /// Where `backup_restore` saved the data it replaced.
        pub safety_copy: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct SettingsGetReq { pub business_id: Option<i64> }

    #[ts(optional_fields = nullable)]
    pub struct SettingsSetReq {
        pub business_id: Option<i64>,
        pub key: String,
        /// `null` removes the key.
        #[ts(type = "unknown")]
        pub value: Value,
    }

    pub struct Settings {
        pub business_id: Option<i64>,
        #[ts(type = "Record<string, unknown>")]
        pub values: BTreeMap<String, Value>,
    }

    #[ts(optional_fields = nullable)]
    pub struct LoadSampleReq { pub seed: Option<u32> }

    /// The result of the `load_sample` job.
    pub struct LoadSampleResult { pub business_id: i64, pub files_imported: i64 }

    pub struct TourScenario {
        pub id: String,
        pub title: String,
        pub look_for: String,
        pub section: Section,
        pub r#ref: Option<RecordRef>,
    }

    pub struct DataSize {
        pub database_bytes: i64,
        /// Copies of imported and attached files.
        pub files_bytes: i64,
        pub files_count: i64,
        /// Backups this app wrote that are still where it wrote them.
        pub backups_bytes: i64,
        pub backups_count: i64,
        pub total_bytes: i64,
    }

    pub struct AppInfo {
        pub version: String,
        pub schema_version: i64,
        pub data_dir: String,
        pub platform: String,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum JobStatus { Queued, Running, Succeeded, Failed, Canceled, Interrupted }

    pub struct JobIdReq { pub job_id: i64 }

    #[ts(optional_fields = nullable)]
    pub struct JobListReq { pub business_id: Option<i64> }

    pub struct Job {
        pub id: i64,
        pub business_id: Option<i64>,
        pub kind: String,
        pub status: JobStatus,
        pub current: i64,
        pub total: Option<i64>,
        pub message: Option<String>,
        /// Shape depends on `kind` (`import_commit`: ImportSummary, `load_sample`:
        /// LoadSampleResult).
        #[ts(type = "unknown")]
        pub result: Option<Value>,
        pub error: Option<String>,
        pub created_at: String,
        pub finished_at: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct AuditListReq {
        pub business_id: i64,
        pub entity: Option<RecordRef>,
        pub page: Option<super::PageReq>,
    }

    pub struct AuditEntry {
        pub id: i64,
        pub at: String,
        pub actor: String,
        pub action: String,
        pub entity: Option<RecordRef>,
        #[ts(type = "unknown")]
        pub detail: Value,
    }

    pub struct AuditPage { pub rows: Vec<AuditEntry>, pub next_cursor: Option<String> }
}

impl AccountKind {
    pub fn from_db(s: &str) -> Self {
        match s {
            "savings" => Self::Savings,
            "credit_card" => Self::CreditCard,
            "processor" => Self::Processor,
            "cash" => Self::Cash,
            "loan" => Self::Loan,
            _ => Self::Checking,
        }
    }
}
