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
/// Exact i128 multipleOf guard over conjunctive positions
/// (mirrors bound_violated traversal): integer instance and
/// integer nonzero divisor outside => definitely violated.
fn multiple_violated(schema: &serde_json::Value, inst: &serde_json::Value) -> bool {
    if let (Some(i), Some(d)) = (
        int128_of(inst),
        schema.get("multipleOf").and_then(int128_of),
    ) {
        if d != 0 && i % d != 0 {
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
                    if multiple_violated(sub, v) {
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
                        if multiple_violated(sub, v) {
                            return true;
                        }
                    }
                }
                sub => {
                    for v in arr {
                        if multiple_violated(sub, v) {
                            return true;
                        }
                    }
                }
            }
        }
    }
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
                        if !known.contains(k) && multiple_violated(additional, v) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    if let Some(all) = obj.get("allOf").and_then(|v| v.as_array()) {
        for sub in all {
            if multiple_violated(sub, inst) {
                return true;
            }
        }
    }
    false
}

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

/// Stage 1.6 Unsupported policy (identical in every lane):
/// a case is outside the exact-guard domain when
/// - the schema contains a "$ref" key (by parsed structure,
///   including \u-escaped spellings), or a float-form bound
///   keyword value (minimum/maximum/exclusive*), or
/// - any numeric token outside strings is an integer outside
///   i128 range, a float with magnitude >= 2^127 - 2^75
///   (f64 ulp band at the top of i128), a nonzero float token
///   underflowing f64 to zero, or
/// - the schema has bound keywords and the instance carries
///   a float-form token (f64 round-trip could flip a bound).
///
/// Float-form multipleOf divisors are Unsupported under the
/// numeric_unsupported policy; everything else delegates.
const BOUND_KEYS: &[&str] = &["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"];
/// 2^127 - 2^75 as decimal digits (f64 ulp band below 2^127).
const FLOAT_BAND_THRESHOLD: &str = "170141183460469193952755440758722396160";

fn walk_has_ref_or_float_bound(v: &serde_json::Value) -> (bool, bool) {
    let mut has_ref = false;
    let mut has_float_bound = false;
    fn rec(v: &serde_json::Value, has_ref: &mut bool, has_float_bound: &mut bool) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, val) in m {
                    if k == "$ref" {
                        *has_ref = true;
                    }
                    if BOUND_KEYS.contains(&k.as_str()) || k == "multipleOf" {
                        if let serde_json::Value::Number(n) = val {
                            if n.is_f64() {
                                *has_float_bound = true;
                            }
                        }
                    }
                    rec(val, has_ref, has_float_bound);
                }
            }
            serde_json::Value::Array(a) => {
                for x in a {
                    rec(x, has_ref, has_float_bound);
                }
            }
            _ => {}
        }
    }
    rec(v, &mut has_ref, &mut has_float_bound);
    (has_ref, has_float_bound)
}

fn schema_has_multiple_keys(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(m) => {
            m.keys().any(|k| k == "multipleOf") || m.values().any(schema_has_multiple_keys)
        }
        serde_json::Value::Array(a) => a.iter().any(schema_has_multiple_keys),
        _ => false,
    }
}

fn schema_has_bound_or_multiple_keys(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(m) => {
            m.keys()
                .any(|k| BOUND_KEYS.contains(&k.as_str()) || k == "multipleOf")
                || m.values().any(schema_has_bound_or_multiple_keys)
        }
        serde_json::Value::Array(a) => a.iter().any(schema_has_bound_or_multiple_keys),
        _ => false,
    }
}

/// Exact decimal magnitude compare: |token| >= threshold_digits?
/// Token grammar (validated by serde): -?digits(.digits)?([eE][+-]?digits)?
fn decimal_abs_ge_threshold(tok: &str, threshold_digits: &str) -> bool {
    let t = tok.trim_start_matches('-');
    let (mantissa, exp10) = match t.find(['e', 'E']) {
        Some(pos) => {
            let e: i64 = t[pos + 1..].parse().unwrap_or(0);
            (&t[..pos], e)
        }
        None => (t, 0),
    };
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((a, b)) => (a, b),
        None => (mantissa, ""),
    };
    let mut digits = format!("{int_part}{frac_part}");
    while digits.len() > 1 && digits.starts_with('0') {
        digits.remove(0);
    }
    if digits.chars().all(|c| c == '0') {
        return false;
    }
    let mut e10 = exp10 - frac_part.len() as i64;
    // Strip trailing zeros from digits, compensating exponent.
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
        e10 += 1;
    }
    // value = digits * 10^e10; order of magnitude:
    let adjusted = digits.len() as i64 + e10;
    let t_digits = threshold_digits;
    let t_adjusted = t_digits.len() as i64;
    if adjusted != t_adjusted {
        return adjusted > t_adjusted;
    }
    // Same order: compare digit strings padded to equal length.
    let mut d = digits.clone();
    while (d.len() as i64) < adjusted {
        d.push('0');
    }
    d.as_str() >= t_digits
}

/// String-aware numeric token scan over raw JSON text: returns
/// (any_out_of_range_int, any_float_form, any_underflow_or_band).
fn scan_numeric_tokens(text: &str) -> (bool, bool, bool, bool) {
    let b = text.as_bytes();
    let mut out_int = false;
    let mut out_float = false;
    let mut out_band = false;
    let mut out_bigint = false;
    let mut i = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    while i < b.len() {
        let c = b[i] as char;
        if in_str {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            i += 1;
            continue;
        }
        let starts_number = c.is_ascii_digit()
            || (c == '-' && i + 1 < b.len() && (b[i + 1] as char).is_ascii_digit());
        if !starts_number {
            i += 1;
            continue;
        }
        let start = i;
        if c == '-' {
            i += 1;
        }
        while i < b.len() && (b[i] as char).is_ascii_digit() {
            i += 1;
        }
        let mut is_float = false;
        if i < b.len() && b[i] == b'.' {
            is_float = true;
            i += 1;
            while i < b.len() && (b[i] as char).is_ascii_digit() {
                i += 1;
            }
        }
        if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
            is_float = true;
            i += 1;
            if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
                i += 1;
            }
            while i < b.len() && (b[i] as char).is_ascii_digit() {
                i += 1;
            }
        }
        let tok = &text[start..i];
        if is_float {
            out_float = true;
            // Underflow: nonzero MANTISSA collapsing to f64 zero
            // (exponent digits alone do not make a token nonzero).
            let mantissa_end = tok.find(['e', 'E']).unwrap_or(tok.len());
            let nonzero = tok[..mantissa_end]
                .chars()
                .any(|ch| ch.is_ascii_digit() && ch != '0');
            let fval: f64 = tok.parse().unwrap_or(0.0);
            if nonzero && fval == 0.0 {
                out_band = true;
            }
            if decimal_abs_ge_threshold(tok, FLOAT_BAND_THRESHOLD) {
                out_band = true;
            }
        } else {
            match tok.parse::<i128>() {
                Ok(v) => {
                    if v >= (1i128 << 53) || v <= -(1i128 << 53) {
                        out_bigint = true;
                    }
                }
                Err(_) => {
                    out_int = true;
                }
            }
        }
    }
    (out_int, out_float, out_band, out_bigint)
}

fn numeric_unsupported(schema: &serde_json::Value, schema_line: &str, instance_line: &str) -> bool {
    let (has_ref, has_float_bound) = walk_has_ref_or_float_bound(schema);
    if has_ref || has_float_bound {
        return true;
    }
    let (s_int, _s_float, s_band, _s_big) = scan_numeric_tokens(schema_line);
    let (i_int, i_float, i_band, i_big) = scan_numeric_tokens(instance_line);
    if s_int || i_int || s_band || i_band {
        return true;
    }
    // Bound keywords or multipleOf + float-form instance
    // token: f64 comparison could round across the boundary
    // (integer multipleOf/exact guards cover int instances).
    (schema_has_bound_or_multiple_keys(schema) && i_float)
        // Large integer instance + multipleOf: the f64 validator
        // can misjudge the satisfied direction at >=2^53 even
        // though the i128 guard decides the violated direction.
        || (schema_has_multiple_keys(schema) && i_big)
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
    if numeric_unsupported(&schema, &schema_line, &instance_line) {
        println!("unsupported");
        return Ok(());
    }
    // serde_json parses out-of-range integers as f64, which
    // rounds -9223372036854775809 to exactly i64::MIN and
    // would wrongly satisfy `minimum: -9223372036854775808`.
    // Guard integral bounds in i128 space (arbitrary
    // precision raw tokens) over conjunctive schema
    // positions before delegating to jsonschema.
    if bound_violated(&schema, &instance) || multiple_violated(&schema, &instance) {
        println!("false");
        return Ok(());
    }
    let validator = jsonschema::validator_for(&schema)?;
    println!("{}", validator.is_valid(&instance));
    Ok(())
}
