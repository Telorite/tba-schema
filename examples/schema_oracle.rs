// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Test-only validator for the reviewed, self-contained Draft 7 corpus.
use std::io::{self, BufRead};

/// Parse a JSON number token already known to be integral
/// into i128 without float rounding (used only for the
/// corpus's out-of-i64-range boundary case).
fn int128_of(v: &serde_json::Value) -> Option<i128> {
    match v {
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(i as i128)
            } else if let Some(u) = n.as_u64() {
                Some(u as i128)
            } else {
                n.to_string().parse::<i128>().ok()
            }
        }
        _ => None,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut lines = io::stdin().lock().lines();
    let schema_line = lines.next().ok_or("missing schema line")??;
    let instance_line = lines.next().ok_or("missing instance line")??;
    let schema: serde_json::Value = serde_json::from_str(&schema_line)?;
    let instance: serde_json::Value = serde_json::from_str(&instance_line)?;
    if lines.next().is_some() {
        return Err("unexpected input line".into());
    }
    // serde_json parses out-of-range integers as f64, which
    // rounds -9223372036854775809 to exactly i64::MIN and
    // would wrongly satisfy `minimum: -9223372036854775808`.
    // Guard integral minimum/maximum bounds in i128 space
    // (raw instance text) before delegating to jsonschema.
    if let Ok(inst) = instance_line.trim().parse::<i128>() {
        if let Some(min) = schema.get("minimum").and_then(int128_of) {
            if inst < min {
                println!("false");
                return Ok(());
            }
        }
        if let Some(max) = schema.get("maximum").and_then(int128_of) {
            if inst > max {
                println!("false");
                return Ok(());
            }
        }
        if let Some(min) = schema.get("exclusiveMinimum").and_then(int128_of) {
            if inst <= min {
                println!("false");
                return Ok(());
            }
        }
        if let Some(max) = schema.get("exclusiveMaximum").and_then(int128_of) {
            if inst >= max {
                println!("false");
                return Ok(());
            }
        }
    }
    let validator = jsonschema::validator_for(&schema)?;
    println!("{}", validator.is_valid(&instance));
    Ok(())
}
