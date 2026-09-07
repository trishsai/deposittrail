//! Passphrase-encrypted backups (Argon2id + XChaCha20-Poly1305).
//!
//! One file. A clear header (format, key-derivation cost, salt, nonce prefix) is followed by
//! 1 MiB chunks, each sealed on its own with the header as associated data; the chunk counter
//! and a "last" mark are part of the nonce, so chunks cannot be reordered, dropped or cut off
//! without the restore failing. Inside is a manifest, a database snapshot and the imported
//! originals. Without a passphrase (only if asked for) the chunks are stored in the clear,
//! each with a SHA-256 to catch damage.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rusqlite::Connection;
use rusqlite::backup::Backup;
use serde_json::json;
use sha2::{Digest, Sha256};

use super::{output_path, require_idle, safe_relative, stored_file};
use crate::api::types::{BackupCreateReq, BackupInfo, BackupReadReq, ExportResult};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::db::restrict_permissions;
use crate::error::{ApiError, ApiResult};

const MAGIC: &[u8; 8] = b"DTBACKUP";
const FORMAT: u8 = 1;
const HEADER: usize = 8 + 1 + 1 + 12 + 16 + 16;
const CHUNK: usize = 1 << 20;
const LAST: u32 = 1 << 31;
/// Argon2id cost for new backups: 64 MiB, three passes.
const MEMORY_KIB: u32 = 64 * 1024;
const PASSES: u32 = 3;
pub const MIN_PASSPHRASE: usize = 8;

fn damaged() -> ApiError {
    ApiError::invalid("wrong passphrase, or the backup file is damaged or incomplete")
}

struct Sealer {
    cipher: Option<XChaCha20Poly1305>,
    header: [u8; HEADER],
}

impl Sealer {
    fn new(header: [u8; HEADER], passphrase: &str) -> ApiResult<Self> {
        if header[9] == 0 {
            return Ok(Self { cipher: None, header });
        }
        let field = |at: usize| {
            u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
        };
        let (memory, passes, lanes) = (field(10), field(14), field(18));
        // The header is not yet authenticated, so bound what it can make us spend.
        if memory > 1024 * 1024 || passes > 12 || lanes > 4 {
            return Err(damaged());
        }
        if passphrase.is_empty() {
            return Err(ApiError::invalid("this backup is encrypted; enter its passphrase"));
        }
        let params = Params::new(memory, passes, lanes, Some(32)).map_err(|_| damaged())?;
        let mut key = [0_u8; 32];
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(passphrase.as_bytes(), &header[22..38], &mut key)
            .map_err(|_| ApiError::internal("could not derive the backup key"))?;
        let cipher = XChaCha20Poly1305::new(&key.into());
        key.fill(0);
        Ok(Self { cipher: Some(cipher), header })
    }

    fn nonce(&self, counter: u64, last: bool) -> XNonce {
        let mut nonce = [0_u8; 24];
        nonce[..16].copy_from_slice(&self.header[38..54]);
        nonce[16..].copy_from_slice(&(counter | u64::from(last) << 63).to_le_bytes());
        nonce.into()
    }

    fn digest(&self, counter: u64, last: bool, data: &[u8]) -> Vec<u8> {
        let mut h = Sha256::new();
        h.update(self.header);
        h.update(counter.to_le_bytes());
        h.update([u8::from(last)]);
        h.update(data);
        h.finalize().to_vec()
    }

    fn seal(&self, counter: u64, last: bool, data: &[u8]) -> ApiResult<Vec<u8>> {
        match &self.cipher {
            Some(c) => c
                .encrypt(&self.nonce(counter, last), Payload { msg: data, aad: &self.header })
                .map_err(|_| ApiError::internal("could not encrypt the backup")),
            None => Ok([data, &self.digest(counter, last, data)].concat()),
        }
    }

    fn open(&self, counter: u64, last: bool, data: &[u8]) -> ApiResult<Vec<u8>> {
        match &self.cipher {
            Some(c) => c
                .decrypt(&self.nonce(counter, last), Payload { msg: data, aad: &self.header })
                .map_err(|_| damaged()),
            None => {
                let at = data.len().checked_sub(32).ok_or_else(damaged)?;
                let (body, sum) = data.split_at(at);
                (self.digest(counter, last, body) == sum).then(|| body.to_vec()).ok_or_else(damaged)
            }
        }
    }
}

struct ChunkWriter<W: Write> {
    out: W,
    sealer: Sealer,
    buffer: Vec<u8>,
    counter: u64,
}

impl<W: Write> ChunkWriter<W> {
    fn emit(&mut self, last: bool) -> io::Result<()> {
        let take = self.buffer.len().min(CHUNK);
        let sealed = self
            .sealer
            .seal(self.counter, last, &self.buffer[..take])
            .map_err(|e| io::Error::other(e.to_string()))?;
        let length = u32::try_from(sealed.len()).map_err(io::Error::other)?;
        self.out.write_all(&(length | if last { LAST } else { 0 }).to_le_bytes())?;
        self.out.write_all(&sealed)?;
        self.buffer.drain(..take);
        self.counter += 1;
        Ok(())
    }

    fn finish(mut self) -> io::Result<W> {
        while self.buffer.len() > CHUNK {
            self.emit(false)?;
        }
        self.emit(true)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

impl<W: Write> Write for ChunkWriter<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.buffer.extend_from_slice(data);
        while self.buffer.len() > CHUNK {
            self.emit(false)?;
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct ChunkReader<R: Read> {
    input: R,
    sealer: Sealer,
    buffer: Vec<u8>,
    at: usize,
    counter: u64,
    done: bool,
}

impl<R: Read> Read for ChunkReader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let fail = || io::Error::new(io::ErrorKind::InvalidData, damaged().to_string());
        while self.at == self.buffer.len() {
            if self.done {
                return Ok(0);
            }
            let mut word = [0_u8; 4];
            self.input.read_exact(&mut word).map_err(|_| fail())?;
            let word = u32::from_le_bytes(word);
            let (length, last) = ((word & !LAST) as usize, word & LAST != 0);
            if length > CHUNK + 64 {
                return Err(fail());
            }
            let mut sealed = vec![0; length];
            self.input.read_exact(&mut sealed).map_err(|_| fail())?;
            self.buffer = self.sealer.open(self.counter, last, &sealed).map_err(|_| fail())?;
            self.at = 0;
            self.counter += 1;
            self.done = last;
        }
        let n = out.len().min(self.buffer.len() - self.at);
        out[..n].copy_from_slice(&self.buffer[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

fn put(out: &mut impl Write, name: &str, size: u64, mut data: impl Read) -> ApiResult<()> {
    out.write_all(
        &u16::try_from(name.len()).map_err(|_| ApiError::internal("name too long"))?.to_le_bytes(),
    )?;
    out.write_all(name.as_bytes())?;
    out.write_all(&size.to_le_bytes())?;
    if io::copy(&mut data.by_ref().take(size), out)? != size {
        return Err(ApiError::internal("a file changed while it was being backed up"));
    }
    Ok(())
}

/// The next entry's name and size, or `None` at the end marker.
fn next_entry(input: &mut impl Read) -> ApiResult<Option<(String, u64)>> {
    let mut len = [0_u8; 2];
    input.read_exact(&mut len).map_err(|_| damaged())?;
    let len = u16::from_le_bytes(len) as usize;
    if len == 0 {
        return Ok(None);
    }
    let mut name = vec![0; len];
    input.read_exact(&mut name).map_err(|_| damaged())?;
    let mut size = [0_u8; 8];
    input.read_exact(&mut size).map_err(|_| damaged())?;
    let name = String::from_utf8(name).map_err(|_| damaged())?;
    Ok(Some((name, u64::from_le_bytes(size))))
}

fn manifest(input: &mut impl Read, encrypted: bool) -> ApiResult<BackupInfo> {
    let (name, size) = next_entry(input)?.ok_or_else(damaged)?;
    if name != "manifest.json" || size > 1 << 20 {
        return Err(damaged());
    }
    let mut text = Vec::new();
    input.take(size).read_to_end(&mut text)?;
    let value: serde_json::Value = serde_json::from_slice(&text).map_err(|_| damaged())?;
    Ok(BackupInfo {
        created_at: value["created_at"].as_str().unwrap_or_default().into(),
        app_version: value["app_version"].as_str().unwrap_or_default().into(),
        schema_version: value["schema_version"].as_i64().unwrap_or_default(),
        businesses: value["businesses"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|b| b.as_str().map(str::to_string))
            .collect(),
        encrypted,
        safety_copy: None,
    })
}

fn open_backup(path: &str, passphrase: &str) -> ApiResult<(ChunkReader<BufReader<File>>, bool)> {
    let file = File::open(path).map_err(|_| ApiError::not_found("that backup file"))?;
    let mut input = BufReader::new(file);
    let mut header = [0_u8; HEADER];
    let not_ours = || ApiError::invalid("that file is not a DepositTrail backup");
    input.read_exact(&mut header).map_err(|_| not_ours())?;
    if &header[..8] != MAGIC {
        return Err(not_ours());
    }
    if header[8] != FORMAT {
        return Err(ApiError::Conflict(
            "this backup was made by a newer version of DepositTrail".into(),
        ));
    }
    let sealer = Sealer::new(header, passphrase)?;
    let encrypted = sealer.cipher.is_some();
    Ok((
        ChunkReader { input, sealer, buffer: Vec::new(), at: 0, counter: 0, done: false },
        encrypted,
    ))
}

/// Write a backup of everything to `path`. An empty passphrase writes it unencrypted.
fn write_backup(ctx: &Ctx, path: &Path, passphrase: &str) -> ApiResult<i64> {
    let snapshot = ctx.data_dir.join("backup-snapshot.sqlite");
    let partial = path.with_extension("partial");
    let result = (|| -> ApiResult<i64> {
        let _ = std::fs::remove_file(&snapshot);
        let source = ctx.db.open_readonly()?;
        let mut copy = Connection::open(&snapshot)?;
        restrict_permissions(&snapshot)?;
        Backup::new(&source, &mut copy)?.run_to_completion(
            256,
            std::time::Duration::from_millis(1),
            None,
        )?;
        // The snapshot is a single file: no write-ahead log to carry with it.
        copy.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;

        let strings = |sql: &str| -> ApiResult<Vec<String>> {
            Ok(copy.prepare(sql)?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
        };
        let businesses = strings("SELECT name FROM businesses ORDER BY id")?;
        let files = strings(
            "SELECT DISTINCT stored_path FROM source_files WHERE stored_path IS NOT NULL ORDER BY 1",
        )?;
        drop(copy);

        let mut header = [0_u8; HEADER];
        header[..8].copy_from_slice(MAGIC);
        header[8] = FORMAT;
        header[9] = u8::from(!passphrase.is_empty());
        header[10..14].copy_from_slice(&MEMORY_KIB.to_le_bytes());
        header[14..18].copy_from_slice(&PASSES.to_le_bytes());
        header[18..22].copy_from_slice(&1_u32.to_le_bytes());
        getrandom::fill(&mut header[22..54])
            .map_err(|_| ApiError::internal("no secure random numbers"))?;

        let file = File::create(&partial)?;
        restrict_permissions(&partial)?;
        let mut output = BufWriter::new(file);
        output.write_all(&header)?;
        let mut out = ChunkWriter {
            out: output,
            sealer: Sealer::new(header, passphrase)?,
            buffer: Vec::new(),
            counter: 0,
        };
        let info = serde_json::to_vec(&json!({
            "created_at": crate::dates::now_utc(),
            "app_version": env!("CARGO_PKG_VERSION"),
            "schema_version": crate::migrations::latest_version(),
            "businesses": businesses,
        }))?;
        put(&mut out, "manifest.json", info.len() as u64, info.as_slice())?;
        let db = File::open(&snapshot)?;
        put(&mut out, "db.sqlite", db.metadata()?.len(), db)?;
        let mut count = 0;
        for relative in files {
            let Some(source) = stored_file(&ctx.data_dir, &relative) else { continue };
            let Ok(source) = File::open(source) else { continue };
            put(&mut out, &relative, source.metadata()?.len(), source)?;
            count += 1;
        }
        out.write_all(&0_u16.to_le_bytes())?;
        out.finish()?.get_ref().sync_all()?;
        std::fs::rename(&partial, path)?;
        Ok(count)
    })();
    let _ = std::fs::remove_file(&snapshot);
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

fn stamp() -> String {
    crate::dates::now_utc().replace([':', '-'], "")
}

/// Op `backup_create`. Write an encrypted backup of all data.
pub fn create(ctx: &Ctx, req: BackupCreateReq) -> ApiResult<ExportResult> {
    let plain = req.unencrypted == Some(true);
    if plain && !req.passphrase.is_empty() {
        return Err(ApiError::invalid(
            "either give a passphrase or ask for no encryption, not both",
        ));
    }
    if !plain && req.passphrase.chars().count() < MIN_PASSPHRASE {
        return Err(ApiError::invalid(format!(
            "use a passphrase of at least {MIN_PASSPHRASE} characters; there is no way to recover it"
        )));
    }
    let name = format!("deposittrail-{}.dtbackup", stamp());
    let path = output_path(ctx, req.dest_path.as_deref(), &name)?;
    let files = write_backup(ctx, &path, &req.passphrase)?;
    ctx.db.write(|tx| {
        audit::append(
            tx,
            NewAudit {
                business_id: None,
                actor: "owner",
                action: "backup.create",
                entity: None,
                detail: json!({
                    "encrypted": !plain, "files": files, "path": path.display().to_string(),
                }),
            },
        )
    })?;
    Ok(ExportResult {
        file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        bytes: i64::try_from(std::fs::metadata(&path)?.len()).unwrap_or(i64::MAX),
        path: path.display().to_string(),
        rows: None,
    })
}

/// Op `backup_inspect`. Decrypt the header and describe a backup without restoring.
pub fn inspect(_ctx: &Ctx, req: BackupReadReq) -> ApiResult<BackupInfo> {
    let (mut reader, encrypted) = open_backup(&req.path, &req.passphrase)?;
    manifest(&mut reader, encrypted)
}

/// Unpack into `staging`, reading to the end so every chunk is verified.
fn unpack(reader: &mut impl Read, staging: &Path) -> ApiResult<()> {
    let mut has_db = false;
    while let Some((name, size)) = next_entry(reader)? {
        let is_db = name == "db.sqlite";
        if !is_db && !safe_relative(&name) {
            return Err(damaged());
        }
        has_db |= is_db;
        let target = staging.join(&name);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
            restrict_permissions(parent)?;
        }
        let mut file = File::create(&target)?;
        restrict_permissions(&target)?;
        if io::copy(&mut reader.by_ref().take(size), &mut file).map_err(|_| damaged())? != size {
            return Err(damaged());
        }
    }
    let mut rest = [0_u8; 1];
    if !has_db || reader.read(&mut rest).map_err(|_| damaged())? != 0 {
        return Err(damaged());
    }
    Ok(())
}

fn schema_of(conn: &Connection) -> ApiResult<Vec<(String, String, Option<String>)>> {
    Ok(conn
        .prepare(
            "SELECT type, name, replace(sql, char(13), '') FROM sqlite_master ORDER BY type, name",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?)
}

/// The unpacked database must be sound, no newer than this app, and have exactly this app's
/// schema (so no added triggers or altered views). Older versions are brought up to date.
fn verify(path: &Path) -> ApiResult<Connection> {
    let broken = |_| ApiError::invalid("the database inside the backup failed its integrity check");
    let mut conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA trusted_schema = OFF; PRAGMA foreign_keys = ON;")?;
    let check: String =
        conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(broken)?;
    if check != "ok" || conn.prepare("PRAGMA foreign_key_check").map_err(broken)?.exists([])? {
        return Err(ApiError::invalid("the database inside the backup failed its integrity check"));
    }
    crate::migrations::migrate(&mut conn)?;
    let mut fresh = Connection::open_in_memory()?;
    crate::migrations::migrate(&mut fresh)?;
    if schema_of(&conn)? != schema_of(&fresh)? {
        return Err(ApiError::invalid(
            "the database inside the backup does not have DepositTrail's layout",
        ));
    }
    let paths = conn
        .prepare("SELECT stored_path FROM source_files WHERE stored_path IS NOT NULL")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    if paths.iter().any(|p| !safe_relative(p)) {
        return Err(ApiError::invalid("the backup names files outside DepositTrail's data folder"));
    }
    Ok(conn)
}

fn remove_tree(dir: &Path) -> ApiResult<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Swap the verified staged data in. Files move first so they can be moved back.
fn swap_in(ctx: &Ctx, staging: &Path, staged: &Connection) -> ApiResult<()> {
    let live: PathBuf = ctx.data_dir.join("files");
    let old = ctx.data_dir.join("files.old");
    let incoming = staging.join("files");
    std::fs::create_dir_all(&incoming)?;
    remove_tree(&old)?;
    std::fs::rename(&live, &old)?;
    let copied = std::fs::rename(&incoming, &live).map_err(ApiError::from).and_then(|()| {
        ctx.db.close_readers();
        let mut target = Connection::open(ctx.db.path())?;
        target.busy_timeout(std::time::Duration::from_secs(10))?;
        // One transaction on the live database: it changes completely or not at all.
        Backup::new(staged, &mut target)?.run_to_completion(
            i32::MAX,
            std::time::Duration::from_millis(20),
            None,
        )?;
        Ok(())
    });
    if copied.is_err() {
        let _ = remove_tree(&live);
        std::fs::rename(&old, &live)?;
    } else {
        remove_tree(&old)?;
    }
    restrict_permissions(&live)?;
    copied
}

/// Op `backup_restore`. Replace local data with a backup (current data is backed up first).
pub fn restore(ctx: &Ctx, req: BackupReadReq) -> ApiResult<BackupInfo> {
    require_idle(ctx)?;
    let staging = ctx.data_dir.join("restore-staging");
    remove_tree(&staging)?;
    let result = (|| -> ApiResult<BackupInfo> {
        let (mut reader, encrypted) = open_backup(&req.path, &req.passphrase)?;
        let mut info = manifest(&mut reader, encrypted)?;
        std::fs::create_dir_all(&staging)?;
        restrict_permissions(&staging)?;
        unpack(&mut reader, &staging)?;
        let staged = verify(&staging.join("db.sqlite"))?;

        let has_data: bool = ctx.db.read(|c| {
            Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM businesses)", [], |r| r.get(0))?)
        })?;
        if has_data {
            let dir = ctx.data_dir.join("safety");
            std::fs::create_dir_all(&dir)?;
            restrict_permissions(&dir)?;
            let path = dir.join(format!("before-restore-{}.dtbackup", stamp()));
            // Protected the same way as the backup being restored.
            write_backup(ctx, &path, if encrypted { &req.passphrase } else { "" })?;
            info.safety_copy = Some(path.display().to_string());
        }
        swap_in(ctx, &staging, &staged)?;
        // Page images belong to the replaced data and are drawn again when needed.
        remove_tree(&ctx.data_dir.join("pages"))?;
        std::fs::create_dir_all(ctx.data_dir.join("pages"))?;
        restrict_permissions(&ctx.data_dir.join("pages"))?;
        Ok(info)
    })();
    remove_tree(&staging)?;
    let info = result?;
    crate::jobs::mark_interrupted(&ctx.db)?;
    ctx.db.write(|tx| {
        audit::append(
            tx,
            NewAudit {
                business_id: None,
                actor: "owner",
                action: "backup.restore",
                entity: None,
                detail: json!({ "backup_created_at": info.created_at }),
            },
        )
    })?;
    Ok(info)
}
