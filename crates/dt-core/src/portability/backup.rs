//! Passphrase-encrypted backups (Argon2id + XChaCha20-Poly1305).
//!
//! Owner: package F.

use crate::api::types::{BackupCreateReq, BackupInfo, BackupReadReq, ExportResult};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `backup_create`. Write an encrypted backup of all data.
pub fn create(_ctx: &Ctx, _req: BackupCreateReq) -> ApiResult<ExportResult> {
    Err(ApiError::NotImplemented("backup_create"))
}

/// Op `backup_inspect`. Decrypt the header and describe a backup without restoring.
pub fn inspect(_ctx: &Ctx, _req: BackupReadReq) -> ApiResult<BackupInfo> {
    Err(ApiError::NotImplemented("backup_inspect"))
}

/// Op `backup_restore`. Replace local data with a backup (current data is backed up first).
pub fn restore(_ctx: &Ctx, _req: BackupReadReq) -> ApiResult<BackupInfo> {
    Err(ApiError::NotImplemented("backup_restore"))
}
