// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! IR-driven code generator CLI: documented Bot API IR -> resolved
//! contract -> backend emission (first backend: Teloxide-flavoured
//! serde types/payloads). Exit 2 = contract validation failed;
//! unsupported boundaries are reported, never silently skipped.

use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;
use tba_schema::contract::{DocumentedIr, parse_teloxide_ir, resolve, resolve_strict};

#[derive(Parser)]
#[command(
    version,
    about = "Generate experimental SDK types from documented Bot API IR"
)]
struct Args {
    /// Input documented-ir.json
    #[arg(long)]
    input: PathBuf,
    /// Output directory (created if missing)
    #[arg(long)]
    out: PathBuf,
    /// Strict release gate (three levels): contract diagnostics
    /// and non-allowlisted input (extractor) diagnostics fail via
    /// resolve_strict, and emit-level losses (new report
    /// diagnostics or unsupported objects) fail before anything is
    /// written — all with exit 2 instead of being reported while
    /// generation proceeds (research lowering).
    #[arg(long)]
    strict: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let text = match std::fs::read_to_string(&args.input) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", args.input.display());
            return ExitCode::from(2);
        }
    };
    // Format auto-detection: teloxide `tba-dom-ir/1` envelopes go
    // through the adapter into the same DocumentedIr/Contract.
    let is_teloxide_ir = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| v.get("format").and_then(|f| f.as_str()).map(str::to_string))
        .as_deref()
        == Some("tba-dom-ir/1");
    let doc: DocumentedIr = if is_teloxide_ir {
        match parse_teloxide_ir(&text) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("error: invalid teloxide IR: {e}");
                return ExitCode::from(2);
            }
        }
    } else {
        match serde_json::from_str(&text) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("error: invalid documented IR: {e}");
                return ExitCode::from(2);
            }
        }
    };
    let contract = match if args.strict {
        resolve_strict(&doc)
    } else {
        resolve(&doc)
    } {
        Ok(c) => c,
        Err(errors) => {
            for e in &errors {
                eprintln!("error: {e}");
            }
            return ExitCode::from(2);
        }
    };
    let output = tba_schema::codegen::emit(&contract);
    if args.strict {
        // Level 3 (emit): losses visible only at generation time
        // must not exit SUCCESS. Contract diagnostics were already
        // gated by resolve_strict; anything new in the report is
        // an emit-level loss. Nothing is written on failure.
        let mut failed = false;
        for d in &output.report.diagnostics {
            if !contract.diagnostics.contains(d) {
                eprintln!("error: strict emit diagnostic: {d}");
                failed = true;
            }
        }
        if !output.report.unsupported_objects.is_empty() {
            eprintln!(
                "error: strict: {} unsupported objects at emit level: {:?}",
                output.report.unsupported_objects.len(),
                output.report.unsupported_objects
            );
            failed = true;
        }
        if failed {
            return ExitCode::from(2);
        }
    }
    if let Err(e) = std::fs::create_dir_all(&args.out) {
        eprintln!("error: cannot create {}: {e}", args.out.display());
        return ExitCode::from(2);
    }
    for (name, content) in &output.files {
        if let Err(e) = std::fs::write(args.out.join(name), content) {
            eprintln!("error: cannot write {name}: {e}");
            return ExitCode::from(2);
        }
    }
    let report = serde_json::to_string_pretty(&output.report).expect("report serializes");
    if let Err(e) = std::fs::write(args.out.join("report.json"), format!("{report}\n")) {
        eprintln!("error: cannot write report.json: {e}");
        return ExitCode::from(2);
    }
    for d in &output.report.diagnostics {
        eprintln!("diagnostic: {d}");
    }
    println!(
        "api_version={} objects={} methods={} unsupported_objects={} diagnostics={}",
        output.report.api_version,
        output.report.objects,
        output.report.methods,
        output.report.unsupported_objects.len(),
        output.report.diagnostics.len()
    );
    ExitCode::SUCCESS
}
