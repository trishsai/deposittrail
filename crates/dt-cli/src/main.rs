//! Headless use: generate and import files, print the home-screen report, time operations.
//!
//! Owner: architect (skeleton); packages extend their commands.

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
  dt-cli bench  <data-dir> [business-id]          time operations
For peak memory run under `/usr/bin/time -l` (macOS).";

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
        ["call", dir, op] => print(&dispatch(&open(dir)?, op, Value::Null)?),
        ["call", dir, op, json] => print(&dispatch(&open(dir)?, op, serde_json::from_str(json)?)?),
        ["bench", dir] => bench(dir, None)?,
        ["bench", dir, business] => bench(dir, Some(business.parse()?))?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn sample(out: &str, seed: u32) -> Result<(), dt_sample::SampleError> {
    let manifest = dt_sample::generate(seed, out.as_ref())?;
    println!("wrote {} files to {out}", manifest.files.len());
    Ok(())
}

fn bench(dir: &str, business: Option<i64>) -> ApiResult<()> {
    let started = Instant::now();
    let ctx = open(dir)?;
    println!("open and migrate: {:?}", started.elapsed());
    let mut ops = vec![("business_list", Value::Null)];
    if let Some(id) = business {
        let args = json!({ "business_id": id });
        ops.extend([("dashboard_get", args.clone()), ("transactions_list", args)]);
    }
    for (op, args) in ops {
        let started = Instant::now();
        let outcome = dispatch(&ctx, op, args);
        let note = outcome.err().map(|e| format!(" ({e})")).unwrap_or_default();
        println!("{op}: {:?}{note}", started.elapsed());
    }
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
