//! Headless use: generate and import files, print the home-screen report, time operations.

mod bench;

use std::process::ExitCode;
use std::time::Instant;

use dt_core::api::dispatch;
use dt_core::api::types::ParseOptions;
use dt_core::{ApiResult, Ctx};
use serde_json::{Value, json};

const USAGE: &str = "usage:
  dt-cli sample <out-dir> [seed]                  write the sample source files
  dt-cli import <data-dir> <business-id> <file>...  import files with suggested mappings
  dt-cli report <data-dir> <business-id>          print the home-screen data as JSON
  dt-cli call   <data-dir> <op> [json-args]       run any operation
  dt-cli bench  <data-dir> [business-id]          time operations, JSON output
  dt-cli bench-synthetic <work-dir> [rows]...     seed and time 10000, 100000 and 500000
                                                  bank rows, with peak memory";

fn open(dir: &str) -> ApiResult<Ctx> {
    Ctx::open(dir.as_ref())
}

fn print(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

fn run(args: &[&str]) -> Result<bool, Box<dyn std::error::Error>> {
    match args {
        ["sample", out] => sample(out, dt_sample::DEFAULT_SEED)?,
        ["sample", out, seed] => sample(out, seed.parse()?)?,
        ["import", dir, business, files @ ..] if !files.is_empty() => {
            let (ctx, business) = (open(dir)?, business.parse()?);
            for file in files {
                let started = Instant::now();
                let summary = dt_core::ingest::import_file(
                    &ctx,
                    business,
                    file.as_ref(),
                    None,
                    ParseOptions::default(),
                )?;
                println!(
                    "{file}: {} accepted, {} rejected, {} to review ({:?})",
                    summary.counts.accepted,
                    summary.counts.rejected,
                    summary.counts.needs_review,
                    started.elapsed()
                );
            }
        }
        ["report", dir, business] => {
            let args = json!({ "business_id": business.parse::<i64>()? });
            print(&dispatch(&open(dir)?, "dashboard_get", args)?);
        }
        ["call", dir, op] => call(dir, op, Value::Null)?,
        ["call", dir, op, json] => call(dir, op, serde_json::from_str(json)?)?,
        ["bench", dir] => print(&bench::run(dir.as_ref(), None)?),
        ["bench", dir, business] => {
            print(&bench::run(dir.as_ref(), Some(business.parse()?))?);
        }
        ["bench-synthetic", work, sizes @ ..] => {
            let mut sizes: Vec<i64> = sizes.iter().map(|s| s.parse()).collect::<Result<_, _>>()?;
            if sizes.is_empty() {
                sizes = vec![10_000, 100_000, 500_000];
            }
            print(&bench::synthetic(work.as_ref(), &sizes)?);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Run one operation. A job it starts is waited for, because it would die with this process;
/// what is printed is then the finished job.
fn call(dir: &str, op: &str, args: Value) -> Result<(), Box<dyn std::error::Error>> {
    let ctx = open(dir)?;
    let reply = dispatch(&ctx, op, args)?;
    let started = reply.as_object().filter(|o| o.len() == 1).and_then(|o| o.get("job_id"));
    let Some(id) = started.and_then(Value::as_i64) else {
        print(&reply);
        return Ok(());
    };
    ctx.jobs.wait(id);
    let job = dispatch(&ctx, "job_get", json!({ "job_id": id }))?;
    print(&job);
    if job["status"] != "succeeded" {
        return Err(format!("the job did not succeed: {}", job["status"]).into());
    }
    Ok(())
}

fn sample(out: &str, seed: u32) -> Result<(), dt_sample::SampleError> {
    let manifest = dt_sample::generate(seed, out.as_ref())?;
    println!("wrote {} files to {out}", manifest.files.len());
    Ok(())
}

fn main() -> ExitCode {
    let owned: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = owned.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
