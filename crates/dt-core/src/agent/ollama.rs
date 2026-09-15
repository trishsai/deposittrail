//! Ollama over loopback only: found, started on demand, unloaded after use and stopped if
//! this process started it.
//!
//! Nothing here contacts a non-loopback address: the URL is checked, proxies and redirects
//! are off, and cloud-hosted models are never listed or used.

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::api::types::ModelInfo;
use crate::error::{ApiError, ApiResult};

pub const BASE_URL: &str = "http://127.0.0.1:11434";

/// How long the model stays loaded after its last request.
pub const KEEP_ALIVE: &str = "60s";
/// After this much idle time the model is unloaded and a server we started is stopped.
const IDLE: Duration = Duration::from_secs(90);
/// Ollama looks for a graphics processor before it answers, which takes up to 30 seconds on a
/// busy computer.
const START_WAIT: Duration = Duration::from_secs(60);
const REQUEST_LIMIT: Duration = Duration::from_secs(240);

#[derive(Default)]
struct State {
    /// The server this process started.
    child: Option<Child>,
    /// Models this process loaded, by server.
    used: Vec<(String, String)>,
    active: usize,
    generation: u64,
}

static STATE: Mutex<State> =
    Mutex::new(State { child: None, used: Vec::new(), active: 0, generation: 0 });

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Accept only `http://` on a loopback host, without credentials or a path.
pub fn loopback_url(url: &str) -> Option<String> {
    let url = url.trim_end_matches('/');
    let rest = url.strip_prefix("http://")?;
    let (host, port) = rest.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    matches!(host, "127.0.0.1" | "localhost" | "[::1]").then(|| format!("http://{host}:{port}"))
}

/// The server address: the `ai.ollama_url` setting, then `DEPOSITTRAIL_OLLAMA_URL`, then
/// Ollama's default. Anything that is not loopback is ignored.
pub fn url(setting: Option<&str>) -> String {
    setting
        .and_then(loopback_url)
        .or_else(|| std::env::var("DEPOSITTRAIL_OLLAMA_URL").ok().as_deref().and_then(loopback_url))
        .unwrap_or_else(|| BASE_URL.to_string())
}

/// The Ollama program. Deliberately not configurable from stored data, so that restoring a
/// backup can never make the app run a different program.
pub fn binary() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("DEPOSITTRAIL_OLLAMA_BIN") {
        return Some(PathBuf::from(explicit)).filter(|p| p.is_file());
    }
    let name = if cfg!(windows) { "ollama.exe" } else { "ollama" };
    let mut places: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| {
            std::env::split_paths(&p).filter(|d| d.is_absolute()).map(|d| d.join(name)).collect()
        })
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        places.extend(
            [
                "/usr/local/bin/ollama",
                "/opt/homebrew/bin/ollama",
                "/Applications/Ollama.app/Contents/Resources/ollama",
            ]
            .map(PathBuf::from),
        );
        if let Some(home) = std::env::var_os("HOME") {
            places.push(
                PathBuf::from(home).join("Applications/Ollama.app/Contents/Resources/ollama"),
            );
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        places.push(PathBuf::from(local).join("Programs/Ollama/ollama.exe"));
    }
    places.into_iter().find(|p| p.is_file())
}

fn agent(limit: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(limit))
        .timeout_connect(Some(Duration::from_secs(2)))
        .proxy(None)
        .max_redirects(0)
        .build()
        .into()
}

fn unavailable(what: &str) -> ApiError {
    ApiError::Unavailable(format!("the local model runtime {what}"))
}

fn get_json(url: &str, limit: Duration) -> ApiResult<Value> {
    let mut response =
        agent(limit).get(url).call().map_err(|_| unavailable("is not responding"))?;
    let text =
        response.body_mut().read_to_string().map_err(|_| unavailable("stopped responding"))?;
    Ok(serde_json::from_str(&text)?)
}

pub fn is_running(base: &str) -> bool {
    get_json(&format!("{base}/api/version"), Duration::from_secs(2)).is_ok()
}

fn is_cloud(name: &str) -> bool {
    let tag = name.rsplit(':').next().unwrap_or("");
    tag == "cloud" || tag.ends_with("-cloud")
}

/// Models installed on a running server, without cloud-hosted ones.
pub fn models(base: &str) -> ApiResult<Vec<ModelInfo>> {
    let tags = get_json(&format!("{base}/api/tags"), Duration::from_secs(5))?;
    Ok(tags["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["remote_host"].is_null() && m["remote_model"].is_null())
        .filter_map(|m| {
            let name = m["name"].as_str()?.to_string();
            (!is_cloud(&name)).then(|| ModelInfo { name, size_bytes: m["size"].as_i64() })
        })
        .collect())
}

/// Models on disk, read from Ollama's manifests so listing them need not start the server.
pub fn models_on_disk() -> Vec<ModelInfo> {
    let root = std::env::var_os("OLLAMA_MODELS").map(PathBuf::from).or_else(|| {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
        Some(PathBuf::from(home).join(".ollama/models"))
    });
    let Some(library) = root.map(|r| r.join("manifests/registry.ollama.ai/library")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let entries = |dir: &std::path::Path| std::fs::read_dir(dir).into_iter().flatten().flatten();
    for model in entries(&library) {
        for tag in entries(&model.path()) {
            let name = format!(
                "{}:{}",
                model.file_name().to_string_lossy(),
                tag.file_name().to_string_lossy()
            );
            if is_cloud(&name) || name.contains("/.") || name.starts_with('.') {
                continue;
            }
            let manifest = std::fs::read(tag.path())
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            let Some(manifest) = manifest else { continue };
            let size = manifest["layers"]
                .as_array()
                .map(|l| l.iter().filter_map(|x| x["size"].as_i64()).sum());
            out.push(ModelInfo { name, size_bytes: size });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The owner's choice if present, otherwise a model known to handle tools, otherwise any.
pub fn choose(models: &[ModelInfo], wanted: Option<&str>) -> Option<String> {
    if let Some(w) = wanted {
        // A chosen model that is gone means no model, not a silent substitute.
        return models.iter().find(|m| m.name == w).map(|m| m.name.clone());
    }
    let chat = || models.iter().filter(|m| !m.name.contains("embed"));
    chat().find(|m| m.name.starts_with("qwen")).or_else(|| chat().next()).map(|m| m.name.clone())
}

/// Make sure a server answers at `base`, starting our own if there is none.
pub fn ensure_running(base: &str, cancel: &dyn Fn() -> bool) -> ApiResult<()> {
    if is_running(base) {
        return Ok(());
    }
    let program = binary().ok_or_else(|| unavailable("is not installed"))?;
    let mut guard = state();
    // A child that has exited must be replaced.
    if guard.child.as_mut().is_some_and(|c| c.try_wait().ok().flatten().is_some()) {
        guard.child = None;
    }
    if guard.child.is_none() {
        let host = base.trim_start_matches("http://");
        let mut serve = Command::new(program);
        serve
            .arg("serve")
            .env("OLLAMA_HOST", host)
            .env("OLLAMA_KEEP_ALIVE", KEEP_ALIVE)
            .env("OLLAMA_NO_CLOUD", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        on_its_own(&mut serve);
        guard.child = Some(serve.spawn().map_err(|_| unavailable("could not be started"))?);
    }
    drop(guard);
    let start = Instant::now();
    while start.elapsed() < START_WAIT {
        if is_running(base) {
            return Ok(());
        }
        if cancel() {
            stop_child();
            return Err(ApiError::Conflict("the investigation was stopped".into()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    stop_child();
    Err(unavailable("did not start in time"))
}

pub struct Reply {
    pub content: String,
    pub tool_calls: Vec<(String, Value)>,
}

/// One chat request, streamed so it can be canceled between chunks.
pub fn chat(base: &str, mut body: Value, cancel: &dyn Fn() -> bool) -> ApiResult<Reply> {
    body["stream"] = json!(true);
    body["think"] = json!(false);
    body["keep_alive"] = json!(KEEP_ALIVE);
    if let Some(model) = body["model"].as_str() {
        let entry = (base.to_string(), model.to_string());
        let mut s = state();
        if !s.used.contains(&entry) {
            s.used.push(entry);
        }
    }
    let url = format!("{base}/api/chat");
    let payload = serde_json::to_string(&body)?;
    let (send, receive) = channel::<Result<String, String>>();
    std::thread::spawn(move || {
        let response = agent(REQUEST_LIMIT)
            .post(&url)
            .header("content-type", "application/json")
            .send(payload.as_str());
        let reader = match response {
            Ok(r) => r.into_body().into_reader(),
            Err(e) => {
                let _ = send.send(Err(e.to_string()));
                return;
            }
        };
        // Bounded: a runaway server cannot fill memory.
        for line in BufReader::new(reader.take(4 * 1024 * 1024)).lines() {
            let line = line.map_err(|e| e.to_string());
            let failed = line.is_err();
            if send.send(line).is_err() || failed {
                break;
            }
        }
    });

    let mut reply = Reply { content: String::new(), tool_calls: Vec::new() };
    let started = Instant::now();
    loop {
        if cancel() {
            return Err(ApiError::Conflict("the investigation was stopped".into()));
        }
        if started.elapsed() > REQUEST_LIMIT {
            return Err(unavailable("took too long"));
        }
        let line = match receive.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(line)) => line,
            Ok(Err(_)) => return Err(unavailable("stopped during the request")),
            Err(RecvTimeoutError::Timeout) => continue,
            // The stream ended without saying it was done.
            Err(RecvTimeoutError::Disconnected) => {
                return Err(unavailable("stopped during the request"));
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let chunk: Value =
            serde_json::from_str(&line).map_err(|_| unavailable("sent an unreadable reply"))?;
        if chunk["error"].is_string() {
            return Err(unavailable("reported an error"));
        }
        reply.content.push_str(chunk["message"]["content"].as_str().unwrap_or(""));
        for call in chunk["message"]["tool_calls"].as_array().into_iter().flatten() {
            if let Some(name) = call["function"]["name"].as_str() {
                reply.tool_calls.push((name.to_string(), call["function"]["arguments"].clone()));
            }
        }
        if chunk["done"] == json!(true) {
            return Ok(reply);
        }
    }
}

/// Marks a period of use; the idle timer starts when the last one ends.
pub struct InUse(());

impl InUse {
    pub fn begin() -> Self {
        let mut s = state();
        s.active += 1;
        s.generation += 1;
        Self(())
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        let generation = {
            let mut s = state();
            s.active = s.active.saturating_sub(1);
            s.generation += 1;
            s.generation
        };
        std::thread::spawn(move || {
            std::thread::sleep(IDLE);
            let idle = {
                let s = state();
                s.generation == generation && s.active == 0
            };
            if idle {
                release();
            }
        });
    }
}

/// Ollama runs each model in a process of its own. In a group of theirs, all of them can be
/// stopped together, and on Windows none opens a console window.
fn on_its_own(serve: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(serve, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(serve, NO_WINDOW);
    #[cfg(not(any(unix, windows)))]
    let _ = serve;
}

#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

fn stop_child() -> bool {
    let Some(mut child) = state().child.take() else { return false };
    #[cfg(unix)]
    {
        let group = format!("-{}", child.id());
        let signal = |name: &str| {
            let _ = Command::new("/bin/kill")
                .args([name, "--", &group])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        };
        // Ask first, so Ollama can finish; then end whatever is left of the group.
        signal("-TERM");
        for _ in 0..50 {
            if child.try_wait().ok().flatten().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        signal("-KILL");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let _ = Command::new(PathBuf::from(root).join("System32").join("taskkill.exe"))
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .creation_flags(NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
    true
}

/// Unload the models this app loaded and stop the server if this app started it.
pub fn release() -> bool {
    let used = std::mem::take(&mut state().used);
    let mut released = false;
    for (base, model) in used {
        let body = json!({ "model": model, "keep_alive": 0 }).to_string();
        released |= agent(Duration::from_secs(10))
            .post(format!("{base}/api/generate"))
            .header("content-type", "application/json")
            .send(body.as_str())
            .is_ok();
    }
    stop_child() || released
}

/// Whether this process has a server of its own running.
pub fn started_server() -> bool {
    state().child.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loopback_addresses_are_used() {
        for ok in ["http://127.0.0.1:11434", "http://localhost:9/", "http://[::1]:11434"] {
            assert!(loopback_url(ok).is_some(), "{ok}");
        }
        for bad in [
            "https://127.0.0.1:11434",
            "http://10.0.0.2:11434",
            "http://127.0.0.1.evil.example:80",
            "http://user@evil.example:80",
            "http://127.0.0.1:11434/path",
            "http://evil.example:11434",
        ] {
            assert!(loopback_url(bad).is_none(), "{bad}");
        }
        assert!(is_cloud("gpt-oss:120b-cloud") && !is_cloud("qwen3.5:4b"));
    }
}
