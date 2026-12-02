// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Test-only validator for the reviewed, self-contained Draft 7 corpus.
use std::io::{self, BufRead};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut lines = io::stdin().lock().lines();
    let schema: serde_json::Value =
        serde_json::from_str(&lines.next().ok_or("missing schema line")??)?;
    let instance: serde_json::Value =
        serde_json::from_str(&lines.next().ok_or("missing instance line")??)?;
    if lines.next().is_some() {
        return Err("unexpected input line".into());
    }
    let validator = jsonschema::validator_for(&schema)?;
    println!("{}", validator.is_valid(&instance));
    Ok(())
}
