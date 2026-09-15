//! DEV ONLY. Exposes `dt_core::api::dispatch` on 127.0.0.1 so the UI can run in a browser for
//! development and automated tests. Never bundled with the app.
//!
//! `dt-bridge [--db <dir>] [--sample] [--port 7878] [--ui-port 1420]`
//!
//! `POST /call {"op": "...", "args": {...}}` returns the result, or an `ErrorBody` with a 4xx/5xx
//! status. `GET /file/<relative path>` serves page images and exports from the data directory.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use dt_core::api::{dispatch, resolve_file};
use dt_core::error::ErrorCode;
use dt_core::{ApiError, ApiResult, Ctx};
use serde::Deserialize;
use serde_json::{Value, json};
use tiny_http::{Method, Request, Server, StatusCode};

const MAX_BODY: u64 = 64 * 1024 * 1024;
const WORKERS: usize = 4;

#[derive(Deserialize)]
struct Call {
    op: String,
    #[serde(default)]
    args: Value,
}

struct Args {
    db: PathBuf,
    sample: bool,
    port: u16,
    ui_port: u16,
}

fn parse_args() -> Result<Args, String> {
    let mut out =
        Args { db: PathBuf::from("target/bridge-data"), sample: false, port: 7878, ui_port: 1420 };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--sample" => out.sample = true,
            "--db" => out.db = args.next().ok_or("--db needs a directory")?.into(),
            "--port" => {
                out.port =
                    args.next().and_then(|p| p.parse().ok()).ok_or("--port needs a number")?
            }
            "--ui-port" => {
                out.ui_port =
                    args.next().and_then(|p| p.parse().ok()).ok_or("--ui-port needs a number")?
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(out)
}

/// Load the sample business unless one already exists.
fn ensure_sample(ctx: &Ctx) -> ApiResult<()> {
    let businesses = dispatch(ctx, "business_list", Value::Null)?;
    if businesses.as_array().is_some_and(|l| l.iter().any(|b| b["is_sample"] == true)) {
        return Ok(());
    }
    let job = dispatch(ctx, "load_sample", Value::Null)?;
    let id = job["job_id"].as_i64().ok_or_else(|| ApiError::internal("no job id"))?;
    ctx.jobs.wait(id);
    let job = dispatch(ctx, "job_get", json!({ "job_id": id }))?;
    match job["error"].as_str() {
        Some(e) => Err(ApiError::internal(e)),
        None => Ok(()),
    }
}

fn value_of<'a>(req: &'a Request, name: &'static str) -> Option<&'a str> {
    req.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str())
}

/// Written by hand so that every answer ends its connection. `tiny_http` can give a new connection
/// to a thread that already holds another; kept alive, that one would hold the new one up for good.
fn respond(req: Request, status: u16, content_type: &str, body: Vec<u8>, origin: Option<&str>) {
    let mut head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Vary: Origin\r\nConnection: close\r\n",
        StatusCode(status).default_reason_phrase(),
        body.len()
    );
    if let Some(o) = origin {
        head.push_str(&format!(
            "Access-Control-Allow-Origin: {o}\r\nAccess-Control-Allow-Headers: Content-Type\r\n\
             Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n"
        ));
    }
    head.push_str("\r\n");
    let mut out = req.into_writer();
    // The client may already have gone away.
    let _ = out
        .write_all(head.as_bytes())
        .and_then(|()| out.write_all(&body))
        .and_then(|()| out.flush());
}

fn error_response(e: &ApiError) -> (u16, Vec<u8>) {
    let status = match e.code() {
        ErrorCode::NotImplemented => 501,
        ErrorCode::UnknownOp | ErrorCode::NotFound => 404,
        ErrorCode::InvalidArgs => 400,
        ErrorCode::Conflict => 409,
        ErrorCode::Unavailable => 503,
        ErrorCode::Internal => 500,
    };
    (status, serde_json::to_vec(&e.body()).unwrap_or_default())
}

fn content_type(path: &std::path::Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("png") => "image/png",
        Some("pdf") => "application/pdf",
        Some("csv") => "text/csv; charset=utf-8",
        Some("html") => "text/plain; charset=utf-8",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

fn handle(ctx: &Ctx, port: u16, ui_port: u16, mut req: Request) {
    const JSON: &str = "application/json";
    // Refuse other web pages (Origin) and DNS rebinding (Host).
    let host_ok = value_of(&req, "Host")
        .is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"));
    let origin = value_of(&req, "Origin").map(str::to_string);
    let ui = [format!("http://127.0.0.1:{ui_port}"), format!("http://localhost:{ui_port}")];
    let allowed = origin.as_deref().filter(|o| ui.iter().any(|u| u == o));
    if !host_ok || (origin.is_some() && allowed.is_none()) {
        return respond(req, 403, "text/plain", b"forbidden".to_vec(), None);
    }
    let method = req.method().clone();
    let url = req.url().to_string();
    match (method, url.as_str()) {
        (Method::Options, _) => respond(req, 204, "text/plain", Vec::new(), allowed),
        (Method::Post, "/call") => {
            // Requiring JSON forces a CORS preflight for any cross-origin caller.
            if !value_of(&req, "Content-Type").is_some_and(|c| c.starts_with(JSON)) {
                return respond(req, 415, "text/plain", b"send JSON".to_vec(), allowed);
            }
            let mut body = Vec::new();
            let outcome = req
                .as_reader()
                .take(MAX_BODY)
                .read_to_end(&mut body)
                .map_err(ApiError::from)
                .and_then(|_| {
                    let call: Call = serde_json::from_slice(&body)
                        .map_err(|e| ApiError::invalid(format!("bad request: {e}")))?;
                    dispatch(ctx, &call.op, call.args)
                })
                .and_then(|v| Ok(serde_json::to_vec(&v)?));
            let (status, body) = match outcome {
                Ok(b) => (200, b),
                Err(e) => error_response(&e),
            };
            respond(req, status, JSON, body, allowed)
        }
        (Method::Get, path) if path.starts_with("/file/") => {
            let found = resolve_file(&ctx.data_dir, &path["/file/".len()..]);
            match found.and_then(|p| std::fs::read(&p).ok().map(|b| (p, b))) {
                Some((p, bytes)) => respond(req, 200, content_type(&p), bytes, allowed),
                None => respond(req, 404, "text/plain", b"not found".to_vec(), allowed),
            }
        }
        _ => respond(req, 404, "text/plain", b"not found".to_vec(), allowed),
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let ctx = Ctx::open(&args.db).map_err(|e| e.to_string())?;
    if let Some(Err(e)) = args.sample.then(|| ensure_sample(&ctx)) {
        eprintln!("warning: sample business not loaded: {e}");
    }
    let server = Arc::new(Server::http(("127.0.0.1", args.port)).map_err(|e| e.to_string())?);
    println!("dt-bridge on http://127.0.0.1:{} (data: {})", args.port, args.db.display());
    let workers: Vec<_> = (0..WORKERS)
        .map(|_| {
            let (server, ctx, port, ui) = (server.clone(), ctx.clone(), args.port, args.ui_port);
            std::thread::spawn(move || {
                while let Ok(req) = server.recv() {
                    handle(&ctx, port, ui, req);
                }
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
