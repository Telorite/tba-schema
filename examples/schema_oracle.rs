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

/// Exact i128 bound check over conjunctive schema positions
/// (properties/items/additionalProperties/allOf). Returns
/// true only when an integral instance definitively
/// violates an integral bound - sound short-circuit to
/// `false`. Non-integral bounds/instances delegate.
fn bound_violated(schema: &serde_json::Value, inst: &serde_json::Value) -> bool {
    if let Some(i) = int128_of(inst) {
        let le = |key: &str| {
            schema
                .get(key)
                .and_then(int128_of)
                .map(|b| i <= b)
                .unwrap_or(true)
        };
        let ge = |key: &str| {
            schema
                .get(key)
                .and_then(int128_of)
                .map(|b| i >= b)
                .unwrap_or(true)
        };
        let lt = |key: &str| {
            schema
                .get(key)
                .and_then(int128_of)
                .map(|b| i < b)
                .unwrap_or(true)
        };
        let gt = |key: &str| {
            schema
                .get(key)
                .and_then(int128_of)
                .map(|b| i > b)
                .unwrap_or(true)
        };
        if !(le("maximum") && ge("minimum") && lt("exclusiveMaximum") && gt("exclusiveMinimum")) {
            return true;
        }
    }
    let Some(obj) = schema.as_object() else {
        return false;
    };
    if let Some(props) = obj.get("properties").and_then(|v| v.as_object()) {
        if let Some(inst_obj) = inst.as_object() {
            for (k, sub) in props {
                if let Some(v) = inst_obj.get(k) {
                    if bound_violated(sub, v) {
                        return true;
                    }
                }
            }
        }
    }
    if let Some(items) = obj.get("items") {
        if let Some(arr) = inst.as_array() {
            match items {
                serde_json::Value::Array(tuple) => {
                    for (sub, v) in tuple.iter().zip(arr.iter()) {
                        if bound_violated(sub, v) {
                            return true;
                        }
                    }
                }
                sub => {
                    for v in arr {
                        if bound_violated(sub, v) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    // Draft 7: additionalProperties does not apply to
    // properties matched by patternProperties. Without a
    // regex engine here, stay conservative: if any
    // patternProperties exist, delegate this level.
    let has_patterns = obj
        .get("patternProperties")
        .and_then(|v| v.as_object())
        .is_some_and(|p| !p.is_empty());
    if !has_patterns {
        if let Some(additional) = obj.get("additionalProperties") {
            if additional.is_object() {
                if let Some(inst_obj) = inst.as_object() {
                    let known: std::collections::HashSet<&String> = obj
                        .get("properties")
                        .and_then(|v| v.as_object())
                        .map(|p| p.keys().collect())
                        .unwrap_or_default();
                    for (k, v) in inst_obj {
                        if !known.contains(k) && bound_violated(additional, v) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    if let Some(all) = obj.get("allOf").and_then(|v| v.as_array()) {
        for sub in all {
            if bound_violated(sub, inst) {
                return true;
            }
        }
    }
    false
}

/// Unsupported numeric/$ref scan over raw JSON texts (Stage 1.6):
/// a schema containing "$ref", or any numeric token outside the
/// i128 range (integer overflow or float magnitude >= 2^127),
/// is outside the exact-guard domain - report "unsupported"
/// instead of a potentially rounded bool.
fn numeric_unsupported(text: &str) -> bool {
    let b = text.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i] as char;
        let starts_number = c.is_ascii_digit()
            || (c == '-' && i + 1 < b.len() && (b[i + 1] as char).is_ascii_digit());
        if !starts_number {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() {
            let ch = b[i] as char;
            if ch.is_ascii_digit() || ch == '.' || ch == 'e' || ch == 'E' || ch == '+' || ch == '-' {
                i += 1;
            } else {
                break;
            }
        }
        let tok = &text[start..i];
        if tok.contains('.') || tok.contains('e') || tok.contains('E') {
            match tok.parse::<f64>() {
                Ok(v) => {
                    if !v.is_finite() || v.abs() >= 170141183460469231731687303715884105728.0 {
                        return true;
                    }
                }
                Err(_) => return true,
            }
        } else if tok.parse::<i128>().is_err() {
            return true;
        }
    }
    false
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
    if schema_line.contains("\"$ref\"") || numeric_unsupported(&schema_line) || numeric_unsupported(&instance_line) {
        println!("unsupported");
        return Ok(());
    }
    // serde_json parses out-of-range integers as f64, which
    // rounds -9223372036854775809 to exactly i64::MIN and
    // would wrongly satisfy `minimum: -9223372036854775808`.
    // Guard integral bounds in i128 space (arbitrary
    // precision raw tokens) over conjunctive schema
    // positions before delegating to jsonschema.
    if bound_violated(&schema, &instance) {
        println!("false");
        return Ok(());
    }
    let validator = jsonschema::validator_for(&schema)?;
    println!("{}", validator.is_valid(&instance));
    Ok(())
}
