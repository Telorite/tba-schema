//! Independent semantic extractor for the official Telegram Bot API
//! C++ server (pinned sources). Produces an Observed IR JSON with
//! per-fact provenance from Clang AST dumps. No documented-IR data
//! is consulted during extraction.
//!
//! Pipeline: inventory (init_methods registrations) -> const table
//! (Client.h) -> helper classification (AST bodies) -> per-handler
//! facts (arg reads, rejects, delegates) -> Json* serializers.

use serde::Serialize;
use serde::de::{DeserializeSeed, Deserializer as _, IgnoredAny, SeqAccess, Visitor};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

const SERVER_COMMIT: &str = "5df614c91dab8662cfbb24a501ec89949fdcfebb";
// Budget-exhaustion diagnostic prefixes: SINGLE source for
// both emission and the completeness attestation derivation,
// so rewording cannot silently flip "closed" to true.
const DOWNSTREAM_BUDGET_MSG: &str = "downstream fixpoint budget exhausted";
const CALLBACK_BUDGET_MSG: &str = "callback expansion budget exhausted";
const TD_COMMIT: &str = "f10611ee1f03f91ddae8185483a1ccfd3d664668";
const CLIENT_CPP_SHA256: &str =
    "e9f7549116ac31fdfe7a66d49265aa482133c24309aea9aa088c7aa820f27cd6";

// ---------- generic AST walk helpers ----------

fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(_) => {
            out.push(v);
            if let Value::Object(m) = v {
                for x in m.values() {
                    walk(x, out);
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                walk(x, out);
            }
        }
        _ => {}
    }
}

fn kind(v: &Value) -> &str {
    v.get("kind").and_then(|k| k.as_str()).unwrap_or("")
}

fn line_of(v: &Value) -> Option<u64> {
    v.get("range")?
        .get("begin")?
        .get("line")?
        .as_u64()
}

fn str_lit(v: &Value) -> Option<String> {
    let raw = v.get("value")?.as_str()?;
    Some(raw.trim_matches('"').to_string())
}

fn decl_ref_name(v: &Value) -> Option<String> {
    v.get("referencedDecl")?
        .get("name")?
        .as_str()
        .map(|s| s.to_string())
}

/// First DeclRefExpr name anywhere in subtree (callee resolution).
fn callee_name(call: &Value) -> Option<String> {
    let inner = call.get("inner")?.as_array()?;
    let first = inner.first()?;
    let mut nodes = Vec::new();
    walk(first, &mut nodes);
    for n in nodes {
        if kind(n) == "DeclRefExpr" {
            if let Some(name) = decl_ref_name(n) {
                return Some(name);
            }
        }
        if kind(n) == "MemberExpr" {
            if let Some(m) = n.get("member").and_then(|m| m.get("name")).and_then(|s| s.as_str()) {
                return Some(m.to_string());
            }
            if let Some(s) = n.get("name").and_then(|s| s.as_str()) {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// Compact positional-arg representation for a call argument node.
fn arg_repr(a: &Value) -> String {
    if kind(a) == "UnaryOperator"
        && a.get("opcode").and_then(|o| o.as_str()) == Some("-")
    {
        let mut sub = Vec::new();
        walk(a, &mut sub);
        if let Some(lit) = sub
            .iter()
            .find(|x| kind(x) == "IntegerLiteral")
            .and_then(|x| x.get("value").and_then(|v| v.as_str()))
        {
            return format!("int:-{lit}");
        }
    }
    let mut nodes = Vec::new();
    walk(a, &mut nodes);
    let mut parts: Vec<String> = Vec::new();
    for n in nodes {
        match kind(n) {
            "StringLiteral" => {
                if let Some(s) = str_lit(n) {
                    parts.push(format!("str:{s}"));
                }
            }
            "IntegerLiteral" => {
                if let Some(s) = n.get("value").and_then(|v| v.as_str()) {
                    parts.push(format!("int:{s}"));
                }
            }
            "FloatingLiteral" => {
                if let Some(s) = n.get("value").and_then(|v| v.as_str()) {
                    parts.push(format!("float:{s}"));
                }
            }
            "DeclRefExpr" => {
                if let Some(s) = decl_ref_name(n) {
                    parts.push(format!("ref:{s}"));
                }
            }
            _ => {}
        }
    }
    if parts.is_empty() {
        kind(a).to_string()
    } else {
        parts.join("+")
    }
}

// ---------- compile DB / clang dumps ----------

fn compile_arguments(entry: &Value) -> Vec<String> {
    let argv: Vec<String> = if let Some(args) = entry.get("arguments").and_then(|a| a.as_array()) {
        args.iter().filter_map(|a| a.as_str().map(|s| s.to_string())).collect()
    } else if let Some(cmd) = entry.get("command").and_then(|c| c.as_str()) {
        // Minimal shell split sufficient for compile_commands entries
        // (no quoted tokens with spaces occur in this project DB).
        cmd.split_whitespace().map(|s| s.to_string()).collect()
    } else {
        vec![]
    };
    let mut result = Vec::new();
    let mut skip_next = false;
    for arg in argv {
        if skip_next {
            skip_next = false;
            continue;
        }
        match arg.as_str() {
            "-o" | "-MF" | "-MT" | "-MQ" => skip_next = true,
            "-c" | "-MD" | "-MMD" | "-MP" => {}
            _ => result.push(arg),
        }
    }
    result
}

struct Ctx {
    root: PathBuf,
    dump_dir: PathBuf,
    entry_dir: String,
    entry_args: Vec<String>,
    refresh: bool,
    line_starts: Vec<usize>,
    /// Names defined as Client:: members in pinned Client.cpp
    /// (text scan), for delegate registration of Query-first
    /// Client-method callees outside the helper/do_/process_
    /// prefixes (e.g. update_allowed_update_types).
    client_methods: BTreeSet<String>,
}

/// Scan Client.cpp text for `Client::<name>` occurrences and
/// collect the identifier following each.
fn scan_client_method_names(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut search = 0usize;
    while let Some(rel) = text[search..].find("Client::") {
        let start = search + rel + "Client::".len();
        let rest = &text[start..];
        let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if !name.is_empty() && name.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
            out.insert(name);
        }
        search = start;
    }
    out
}

impl Ctx {
    /// Line (1-based) for a node in Client.cpp: explicit `line`
    /// when Clang emitted it, else binary search on byte offset
    /// (Clang JSON omits unchanged line/col fields).
    fn line_at(&self, v: &Value) -> Option<u64> {
        fn offset_line(ctx_line_starts: &[usize], offset: usize) -> u64 {
            match ctx_line_starts.binary_search(&offset) {
                Ok(i) => i as u64 + 1,
                Err(i) => i as u64,
            }
        }
        fn deep_loc(v: &Value, prefer_expansion: bool) -> Option<(Option<u64>, Option<usize>)> {
            match v {
                Value::Object(m) => {
                    if prefer_expansion {
                        for key in ["expansionLoc", "spellingLoc"] {
                            if let Some(sub) = m.get(key) {
                                if let Some(r) = deep_loc(sub, prefer_expansion) {
                                    return Some(r);
                                }
                            }
                        }
                    }
                    let line = m.get("line").and_then(|l| l.as_u64());
                    let off = m.get("offset").and_then(|o| o.as_u64()).map(|o| o as usize);
                    if line.is_some() || off.is_some() {
                        return Some((line, off));
                    }
                    for x in m.values() {
                        if let Some(r) = deep_loc(x, prefer_expansion) {
                            return Some(r);
                        }
                    }
                    None
                }
                Value::Array(a) => a.iter().find_map(|x| deep_loc(x, prefer_expansion)),
                _ => None,
            }
        }
        let range = v.get("range")?;
        // Macro-expansion locations point at the call site in
        // Client.cpp; prefer them when present.
        if let Some((line, off)) = deep_loc(range, true) {
            if let Some(line) = line {
                // Only trust deep lines from expansionLoc subtrees:
                // a plain begin.line is handled below identically.
                return Some(line);
            }
            if let Some(off) = off {
                return Some(offset_line(&self.line_starts, off));
            }
        }
        let begin = range.get("begin")?;
        if let Some(line) = begin.get("line").and_then(|l| l.as_u64()) {
            return Some(line);
        }
        let offset = begin.get("offset")?.as_u64()? as usize;
        Some(offset_line(&self.line_starts, offset))
    }

    fn dump_cache_path(&self, filter: &str) -> PathBuf {
        let sanitized: String = filter
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
            .collect();
        self.dump_dir.join(format!("{sanitized}.json"))
    }

    fn dump(&self, filter: &str) -> Result<Vec<Value>, String> {
        let cache = self.dump_cache_path(filter);
        if cache.exists() && !self.refresh {
            // Stream from the file instead of materializing the whole
            // dump text as a String first (dumps reach ~17 MiB; the
            // Value tree dominates RSS but the text copy is pure waste).
            // Elements are pruned during the parse (loc/range data no
            // consumer reads), so the returned trees are the pruned
            // form; the on-disk cache stays complete.
            let file = std::fs::File::open(&cache).map_err(|e| e.to_string())?;
            let reader = std::io::BufReader::new(file);
            let mut de = serde_json::Deserializer::from_reader(reader);
            let objs = de
                .deserialize_seq(CollectPrunedMatching { pred: |_| true, out: Vec::new() })
                .map_err(|e| e.to_string())?;
            // Trailing garbage after a valid array must fail like the
            // old from_reader::<Vec<_>> parse did (from_trait checks end).
            de.end().map_err(|e| e.to_string())?;
            return Ok(objs);
        }
        let clang = std::env::var_os("CLANGXX").unwrap_or_else(|| "/usr/bin/clang++".into());
        let mut cmd = Command::new(clang);
        cmd.args(&self.entry_args)
            .args(["-Xclang", "-ast-dump=json", "-Xclang", &format!("-ast-dump-filter={filter}"), "-fsyntax-only"])
            .current_dir(&self.entry_dir);
        let out = cmd.output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!(
                "clang dump failed for {filter}: {}",
                String::from_utf8_lossy(&out.stderr)[..400.min(out.stderr.len())].to_string()
            ));
        }
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let mut objs = Vec::new();
        let mut stream = serde_json::Deserializer::from_str(&text).into_iter::<Value>();
        while let Some(v) = stream.next() {
            objs.push(v.map_err(|e| e.to_string())?);
        }
        std::fs::create_dir_all(&self.dump_dir).map_err(|e| e.to_string())?;
        let cache_file = std::fs::File::create(&cache).map_err(|e| e.to_string())?;
        let mut writer = std::io::BufWriter::new(cache_file);
        serde_json::to_writer(&mut writer, &objs).map_err(|e| e.to_string())?;
        // Explicit flush: BufWriter's drop-flush errors are ignored, so
        // without this a full disk could leave a truncated cache while
        // dump() reported success (the old fs::write propagated).
        std::io::Write::flush(&mut writer).map_err(|e| e.to_string())?;
        // Return the pruned form (cache on disk stays complete), matching
        // the cache-hit read path above.
        Ok(objs.iter().map(prune_value_tree).collect())
    }
}

// ---------- const table (Client.h textual, evaluated) ----------

fn parse_int_literal(t: &str) -> Option<i64> {
    // C++ integer-literal semantics: suffixes (u/l/ll, any case), digit
    // separators ('), binary (0b), hex (0x), and octal (leading 0) forms.
    // A leading-zero token containing 8/9 is invalid C++, never decimal.
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if rest.is_empty() || !rest.as_bytes()[0].is_ascii_digit() {
        return None;
    }
    // Digit separators must sit between digits of the literal's base
    // (reject `100'`, `1''000`, and separator-before-suffix `100'u`).
    let is_hex = rest.starts_with("0x") || rest.starts_with("0X");
    let digit_ok = |c: char| {
        if is_hex { c.is_ascii_hexdigit() } else { c.is_ascii_digit() }
    };
    let rest_chars: Vec<char> = rest.chars().collect();
    for (idx, ch) in rest_chars.iter().enumerate() {
        if *ch == '\'' {
            let prev_ok = idx > 0 && digit_ok(rest_chars[idx - 1]);
            let next_ok = idx + 1 < rest_chars.len() && digit_ok(rest_chars[idx + 1]);
            if !prev_ok || !next_ok {
                return None;
            }
        }
    }
    // Suffix grammar: [u](l|ll) | (l|ll)[u], case-insensitive letters.
    // Unsigned-suffixed literals fail closed (None): this evaluator is
    // signed-i64 only, and unsigned wrap semantics (e.g. `-1u`, `1u-2`)
    // must never be silently reinterpreted as signed values.
    let suffix_start = rest
        .char_indices()
        .rev()
        .find(|(_idx, c)| !matches!(c, 'u' | 'U' | 'l' | 'L'))
        .map(|(idx, c)| idx + c.len_utf8())
        .unwrap_or(0);
    let suffix = &rest[suffix_start..];
    let suffix_lower = suffix.to_ascii_lowercase();
    if !suffix.is_empty() {
        if !matches!(suffix_lower.as_str(), "u" | "l" | "ll" | "ul" | "lu" | "ull" | "llu") {
            return None;
        }
        if suffix_lower.contains('u') {
            return None;
        }
    }
    let cleaned: String = rest[..suffix_start]
        .chars()
        .filter(|c| *c != '\'')
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    let magnitude: i128 = if let Some(hex) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        i128::from_str_radix(hex, 16).ok()?
    } else if let Some(bin) = cleaned
        .strip_prefix("0b")
        .or_else(|| cleaned.strip_prefix("0B"))
    {
        i128::from_str_radix(bin, 2).ok()?
    } else if cleaned.len() > 1 && cleaned.starts_with('0') {
        if !cleaned.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
            return None;
        }
        i128::from_str_radix(&cleaned, 8).ok()?
    } else {
        cleaned.parse::<i128>().ok()?
    };
    let signed = if neg { -magnitude } else { magnitude };
    i64::try_from(signed).ok()
}

fn eval_int_expr(expr: &str, consts: &BTreeMap<String, i64>, depth: usize) -> Option<i64> {
    if depth > 8 {
        return None;
    }
    let expr = expr.trim().trim_end_matches(';');
    // shifts (below additive in C++ precedence)
    {
        let mut parens = 0i32;
        let bytes: Vec<char> = expr.chars().collect();
        let mut i = bytes.len();
        while i >= 2 {
            i -= 1;
            match bytes[i] {
                '(' => parens += 1,
                ')' => parens -= 1,
                '<' | '>' if parens == 0 && i + 1 < bytes.len() && bytes[i] == bytes[i + 1] => {
                    let l: String = bytes[..i].iter().collect();
                    let r: String = bytes[i + 2..].iter().collect();
                    let (a, b) = (
                        eval_int_expr(&l, consts, depth + 1)?,
                        eval_int_expr(&r, consts, depth + 1)?,
                    );
                    let shift = u32::try_from(b).ok()?;
                    if shift >= 64 {
                        return None;
                    }
                    return if bytes[i] == '<' {
                        // checked_shl only validates the amount; go through
                        // i128 so left-shift value overflow fails closed.
                        (a as i128)
                            .checked_shl(shift)
                            .and_then(|v| i64::try_from(v).ok())
                    } else {
                        a.checked_shr(shift)
                    };
                }
                _ => {}
            }
        }
    }
    // lowest precedence: + - (binary only: previous non-space token must be
    // an operand end, so unary signs in `5--3` / `5*-3` are not split points)
    let is_binary_at = |bytes: &[char], i: usize| -> bool {
        if i == 0 {
            return false;
        }
        let mut j = i - 1;
        while bytes[j].is_whitespace() {
            if j == 0 {
                return false;
            }
            j -= 1;
        }
        bytes[j].is_ascii_alphanumeric() || bytes[j] == '_' || bytes[j] == ')'
    };
    let mut level = None;
    let mut parens = 0i32;
    let bytes: Vec<char> = expr.chars().collect();
    for i in (0..bytes.len()).rev() {
        match bytes[i] {
            '(' => parens += 1,
            ')' => parens -= 1,
            '+' | '-' if parens == 0 && is_binary_at(&bytes, i) => {
                level = Some((i, bytes[i]));
                break;
            }
            _ => {}
        }
    }
    if let Some((i, op)) = level {
        let l: String = bytes[..i].iter().collect();
        let r: String = bytes[i + 1..].iter().collect();
        let (a, b) = (
            eval_int_expr(&l, consts, depth + 1)?,
            eval_int_expr(&r, consts, depth + 1)?,
        );
        return if op == '+' { a.checked_add(b) } else { a.checked_sub(b) };
    }
    let mut level = None;
    let mut parens = 0i32;
    for i in (0..bytes.len()).rev() {
        match bytes[i] {
            '(' => parens += 1,
            ')' => parens -= 1,
            '*' | '/' if parens == 0 => {
                level = Some((i, bytes[i]));
                break;
            }
            _ => {}
        }
    }
    if let Some((i, op)) = level {
        let l: String = bytes[..i].iter().collect();
        let r: String = bytes[i + 1..].iter().collect();
        let (a, b) = (
            eval_int_expr(&l, consts, depth + 1)?,
            eval_int_expr(&r, consts, depth + 1)?,
        );
        return if op == '*' { a.checked_mul(b) } else { a.checked_div(b) };
    }
    let t = expr.trim();
    if t.starts_with('(') {
        // Strip one fully-wrapping parenthesis layer only when the opening
        // paren closes exactly at the end (not `(1)+(2)`).
        let mut depth_parens = 0i32;
        let mut wraps = false;
        for (idx, ch) in t.char_indices() {
            match ch {
                '(' => depth_parens += 1,
                ')' => {
                    depth_parens -= 1;
                    if depth_parens == 0 {
                        // Only the FIRST return to depth 0 may wrap the
                        // whole expression (else `(long)(1+2)` mis-strips).
                        wraps = idx == t.len() - 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        if wraps && depth_parens == 0 {
            return eval_int_expr(&t[1..t.len() - 1], consts, depth + 1);
        }
        // C-style cast of a constant expression: only value-preserving
        // casts are evaluated — the guaranteed-64-bit signed family
        // (int64_t/long long, and `long` on the pinned LP64 server
        // targets) by identity, and int32-family casts only when the
        // operand fits i32. Every other cast (narrowing, unsigned,
        // bool, floating, pointer, unknown type) fails closed to None
        // instead of discarding the cast type and minting a wrong value.
        if let Some(close) = t.find(')') {
            let inner = &t[1..close];
            let rest = t[close + 1..].trim();
            let type_like = !inner.trim().is_empty()
                && inner.chars().all(|c| {
                    c.is_ascii_alphanumeric()
                        || matches!(c, '_' | ':' | ' ' | '<' | '>' | ',' | '&' | '*')
                })
                && !inner.trim().starts_with(|c: char| c.is_ascii_digit());
            if type_like && !rest.is_empty() {
                let normalized = inner.split_whitespace().collect::<Vec<_>>().join(" ");
                let operand = eval_int_expr(rest, consts, depth + 1)?;
                return match normalized.as_str() {
                    "int64_t" | "long long" | "long long int" | "signed long long"
                    | "__int64" | "long" | "long int" | "signed long" => Some(operand),
                    "int32_t" | "int" | "signed int" | "signed" => {
                        i32::try_from(operand).ok().map(i64::from)
                    }
                    _ => None,
                };
            }
        }
        return None;
    }
    if let Some(name) = t.strip_prefix('-') {
        if let Some(v) = consts.get(name.trim()).copied() {
            return v.checked_neg();
        }
    }
    if let Some(name) = t.strip_prefix('+') {
        if let Some(v) = consts.get(name.trim()).copied() {
            return Some(v);
        }
    }
    if let Some(v) = parse_int_literal(t) {
        return Some(v);
    }
    consts.get(t).copied()
}

fn strip_cpp_comments(text: &str) -> String {
    // Replace // and /* */ comments with spaces (newlines preserved),
    // string/char literals untouched. Constants minted from commented-out
    // code are unsound, so scanning must never see comment interiors.
    #[derive(PartialEq)]
    enum Mode {
        Normal,
        Line,
        Block,
        Str,
        Chr,
        Raw,
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut mode = Mode::Normal;
    let mut raw_delim = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match mode {
            Mode::Normal => {
                if c == '/' && next == Some('/') {
                    mode = Mode::Line;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if c == '/' && next == Some('*') {
                    mode = Mode::Block;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if c == 'R' && next == Some('"') {
                    // Raw string R"delim( ... )delim": copy verbatim until
                    // the exact terminator; interiors are never code.
                    let mut j = i + 2;
                    let mut delim = String::new();
                    while j < chars.len()
                        && chars[j] != '('
                        && j - (i + 2) <= 16
                        && !matches!(chars[j], ')' | '"' | '\\' | ' ' | '\t')
                    {
                        delim.push(chars[j]);
                        j += 1;
                    }
                    if j < chars.len() && chars[j] == '(' {
                        raw_delim = delim;
                        mode = Mode::Raw;
                        for k in i..=j {
                            out.push(chars[k]);
                        }
                        i = j + 1;
                    } else {
                        out.push(c);
                        i += 1;
                    }
                } else {
                    if c == '"' {
                        mode = Mode::Str;
                    } else if c == '\''
                        && !(i > 0 && chars[i - 1].is_ascii_alphanumeric())
                    {
                        // A `'` right after an alphanumeric is a digit
                        // separator (1'000), not a char-literal opener.
                        mode = Mode::Chr;
                    }
                    out.push(c);
                    i += 1;
                }
            }
            Mode::Line => {
                if c == '\\' && next == Some('\n') {
                    // Line splicing happens before comment removal in
                    // C++: a spliced // comment continues on the next line.
                    out.push(' ');
                    out.push('\n');
                    i += 2;
                    continue;
                }
                if c == '\\'
                    && next == Some('\r')
                    && chars.get(i + 2).copied() == Some('\n')
                {
                    // CRLF line splice: same continuation, both bytes blanked.
                    out.push(' ');
                    out.push(' ');
                    out.push('\n');
                    i += 3;
                    continue;
                }
                if c == '\n' {
                    mode = Mode::Normal;
                    out.push(c);
                } else {
                    out.push(' ');
                }
                i += 1;
            }
            Mode::Raw => {
                if c == ')' {
                    let closing: String = format!("){}\"", raw_delim);
                    let have: String = chars[i..]
                        .iter()
                        .take(closing.chars().count())
                        .collect();
                    if have == closing {
                        for ch in have.chars() {
                            out.push(ch);
                        }
                        i += closing.chars().count();
                        mode = Mode::Normal;
                        continue;
                    }
                }
                out.push(c);
                i += 1;
            }
            Mode::Block => {
                if c == '\n' {
                    out.push(c);
                    i += 1;
                } else if c == '*' && next == Some('/') {
                    mode = Mode::Normal;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else {
                    out.push(' ');
                    i += 1;
                }
            }
            Mode::Str | Mode::Chr => {
                out.push(c);
                if c == '\\' && next.is_some() {
                    out.push(next.unwrap());
                    i += 2;
                    continue;
                }
                if (mode == Mode::Str && c == '"') || (mode == Mode::Chr && c == '\'') {
                    mode = Mode::Normal;
                }
                i += 1;
            }
        }
    }
    out.into_iter().collect()
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => {
            (first.is_ascii_alphabetic() || first == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        None => false,
    }
}

fn mask_literals(chars: &[char]) -> Vec<char> {
    // Blank string/char/raw-string literal contents (quotes included) to
    // spaces, preserving char indices and newlines. Digit-separator `'`
    // after an alphanumeric does not open a char literal.
    #[derive(PartialEq)]
    enum M {
        Normal,
        Str,
        Chr,
        Raw,
    }
    let mut mode = M::Normal;
    let mut raw_delim = String::new();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match mode {
            M::Normal => {
                if c == 'R' && next == Some('"') {
                    let mut j = i + 2;
                    let mut delim = String::new();
                    while j < chars.len()
                        && chars[j] != '('
                        && j - (i + 2) <= 16
                        && !matches!(chars[j], ')' | '"' | '\\' | ' ' | '\t')
                    {
                        delim.push(chars[j]);
                        j += 1;
                    }
                    if j < chars.len() && chars[j] == '(' {
                        raw_delim = delim;
                        mode = M::Raw;
                        for _ in i..=j {
                            out.push(' ');
                        }
                        i = j + 1;
                        continue;
                    }
                    out.push(c);
                    i += 1;
                } else if c == '"' {
                    mode = M::Str;
                    out.push(' ');
                    i += 1;
                } else if c == '\'' && !(i > 0 && chars[i - 1].is_ascii_alphanumeric()) {
                    mode = M::Chr;
                    out.push(' ');
                    i += 1;
                } else {
                    out.push(c);
                    i += 1;
                }
            }
            M::Str | M::Chr => {
                if c == '\\' && next.is_some() {
                    out.push(' ');
                    out.push(if next.unwrap() == '\n' { '\n' } else { ' ' });
                    i += 2;
                    continue;
                }
                out.push(if c == '\n' { '\n' } else { ' ' });
                if (mode == M::Str && c == '"') || (mode == M::Chr && c == '\'') {
                    mode = M::Normal;
                }
                i += 1;
            }
            M::Raw => {
                if c == ')' {
                    let closing: String = format!("){}\"", raw_delim);
                    let have: String = chars[i..]
                        .iter()
                        .take(closing.chars().count())
                        .collect();
                    if have == closing {
                        for _ in have.chars() {
                            out.push(' ');
                        }
                        i += closing.chars().count();
                        mode = M::Normal;
                        continue;
                    }
                }
                out.push(if c == '\n' { '\n' } else { ' ' });
                i += 1;
            }
        }
    }
    out
}

fn brace_positions(chars: &[char]) -> (i32, i32, Option<usize>, Option<usize>) {
    // Count braces outside string/char/raw literals; returns (opens,
    // closes, first-open index, last-close index) in char indices.
    let masked = mask_literals(chars);
    let mut opens = 0i32;
    let mut closes = 0i32;
    let mut first_open = None;
    let mut last_close = None;
    for (idx, c) in masked.iter().enumerate() {
        match c {
            '{' => {
                opens += 1;
                if first_open.is_none() {
                    first_open = Some(idx);
                }
            }
            '}' => {
                closes += 1;
                last_close = Some(idx);
            }
            _ => {}
        }
    }
    (opens, closes, first_open, last_close)
}

fn const_table(client_h: &Path, client_cpp: &Path) -> BTreeMap<String, i64> {
    let mut consts = BTreeMap::new();
    for path in [client_h, client_cpp] {
        let Ok(raw_text) = std::fs::read_to_string(path) else { continue };
        // Comments stripped first, then literal interiors masked: scanning
        // (including multi-line raw strings) only ever sees real code.
        let stripped = strip_cpp_comments(&raw_text);
        let text: String = mask_literals(&stripped.chars().collect::<Vec<_>>())
            .into_iter()
            .collect();
        // Enum-block state: entries are minted only inside an actual enum
        // body. Assignment statements and other uppercase lines in function
        // bodies are never enum entries.
        let mut in_enum = false;
        let mut pending_enum = false;
        let mut enum_depth: i32 = 0;
        fn process_entries(segment: &str, consts: &mut BTreeMap<String, i64>) {
            // Preserve the historical minting domain (explicit ALL-CAPS
            // entries only) but scope it to actual enum bodies: implicit
            // enumerators and mixed-case names stay symbolic rather than
            // expanding the pinned const table/IR by accident.
            for entry in segment.split(',') {
                let entry = entry.trim().trim_end_matches(';').trim();
                if entry.is_empty() {
                    continue;
                }
                let Some((name, expr)) = entry.split_once('=') else {
                    continue;
                };
                let name = name.trim();
                let all_caps = !name.is_empty()
                    && name.chars().next().is_some_and(|c| c.is_ascii_uppercase() || c == '_')
                    && name
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
                if !all_caps {
                    continue;
                }
                if let Some(v) = eval_int_expr(expr, consts, 0) {
                    consts.insert(name.to_string(), v);
                }
            }
        }
        for raw_line in text.lines() {
            let line = raw_line.trim();
            // static constexpr <type> NAME = EXPR;
            if let Some(rest) = line.strip_prefix("static constexpr") {
                if let Some(eq) = rest.find('=') {
                    let lhs: Vec<&str> = rest[..eq].split_whitespace().collect();
                    if let Some(name) = lhs.last() {
                        if is_identifier(name) {
                            if let Some(v) = eval_int_expr(&rest[eq + 1..], &consts, 0) {
                                consts.insert(name.to_string(), v);
                            }
                        }
                    }
                }
                continue;
            }
            if in_enum {
                let line_chars: Vec<char> = raw_line.chars().collect();
                let (opens, closes, _first, last_close) = brace_positions(&line_chars);
                let entry_end = if closes > 0 {
                    last_close.unwrap_or(line_chars.len())
                } else {
                    line_chars.len()
                };
                let entry_text: String = line_chars[..entry_end].iter().collect();
                process_entries(&entry_text, &mut consts);
                enum_depth += opens - closes;
                if enum_depth <= 0 {
                    in_enum = false;
                    enum_depth = 0;
                }
                continue;
            }
            if pending_enum
                || line.starts_with("enum ")
                || line.starts_with("enum\t")
                || line == "enum"
            {
                let line_chars: Vec<char> = raw_line.chars().collect();
                let (_opens, _closes, first_open, _last) = brace_positions(&line_chars);
                // A '(' before the first '{' is a function declarator
                // (`enum Mode get_mode() {`), not an enum body.
                let first_paren = mask_literals(&line_chars)
                    .iter()
                    .position(|c| *c == '(');
                if first_paren.is_some_and(|p| first_open.map_or(true, |o| p < o)) {
                    pending_enum = false;
                    continue;
                }
                if let Some(open) = first_open {
                    pending_enum = false;
                    let segment: Vec<char> = line_chars[open + 1..].to_vec();
                    let (opens, closes, _fo, last_close) = brace_positions(&segment);
                    let entry_end = if closes > 0 {
                        last_close.unwrap_or(segment.len())
                    } else {
                        segment.len()
                    };
                    let entry_text: String = segment[..entry_end].iter().collect();
                    process_entries(&entry_text, &mut consts);
                    if closes > opens {
                        in_enum = false;
                        enum_depth = 0;
                    } else {
                        in_enum = true;
                        enum_depth = opens - closes + 1;
                    }
                } else if line.contains(';') {
                    // Opaque declaration (`enum class E : int;`) or a
                    // terminated header: never consume a later brace line.
                    pending_enum = false;
                } else {
                    pending_enum = true;
                }
                continue;
            }
        }
    }
    consts
}

fn resolve_arg_repr(repr: &str, consts: &BTreeMap<String, i64>) -> String {
    if let Some(name) = repr.strip_prefix("ref:") {
        if let Some(v) = consts.get(name) {
            return format!("{v}/*{name}*/");
        }
    }
    repr.to_string()
}

// ---------- IR output types ----------

#[derive(Serialize, Clone)]
struct Fact {
    field: String,
    helper: String,
    args: Vec<String>,
    line: Option<u64>,
    via: String,
}

#[derive(Serialize, Clone)]
struct RejectFact {
    line: Option<u64>,
    error_code: Option<String>,
    messages: Vec<String>,
}

#[derive(Serialize, Clone)]
struct DependencyFact {
    condition_field: String,
    condition_kind: String,
    line: Option<u64>,
    conditioned_fields: Vec<String>,
}

/// A primary make_object construction dispatched to TDLib:
/// ctor name plus, per explicit argument position, the
/// documented field traced through the variable binding
/// (None when untraced). Enables renamed-field positional
/// matching (user_id -> bot_user_id) in the comparator.
/// One call-site signature observation: callee name plus the
/// normalized type of its first explicit argument (used to
/// match delegate constructions to the overload actually
/// called from this method's chain).
#[derive(Serialize, Clone, Debug, PartialEq)]
struct CallSig {
    callee: String,
    arg0_type: String,
    /// Normalized types of all explicit argument expressions
    /// joined by '+', for typesig-level overload selection.
    typesig: String,
    /// first_param_family per argument joined by '+'.
    families: String,
}

#[derive(Serialize, Clone, Debug)]
struct DispatchEdge {
    ctor: String,
    callback: String,
    line: Option<u64>,
    /// Producing delegate name when downstream-merged (""
    /// for handler-local dispatch sites).
    origin: String,
}

#[derive(Serialize, Clone, Debug)]
struct PrimaryConstruction {
    ctor: String,
    line: Option<u64>,
    /// Normalized parameter-type signature of the containing
    /// function definition (separates overloads merged by name
    /// in delegate dumps, e.g. get_location Query vs JsonObject).
    sig: Vec<String>,
    /// True when recorded from the method's own handler facts
    /// (false when merged in from a downstream delegate).
    direct: bool,
    /// Producing delegate name when downstream-merged (""
    /// for handler-local constructions): exact call-site
    /// provenance for sig-family matching in the comparator.
    origin: String,
    /// Documented fields traced in enclosing IfStmt conditions
    /// (branch guards, e.g. live_period -> liveLocation branch).
    guards: Vec<String>,
    fields: Vec<Option<String>>,
}

#[derive(Serialize, Clone)]
struct MethodFact {
    callbacks: Vec<String>,
    callback_result_types: Vec<String>,
    answer_kinds: Vec<String>,
    primary_request_types: Vec<String>,
    primary_constructions: Vec<PrimaryConstruction>,
    dispatch_edges: Vec<DispatchEdge>,
    call_sigs: Vec<CallSig>,
    full_mode_serializers: Vec<String>,
    gate_fields: Vec<String>,
    converted_fields: Vec<String>,
    direct_request_types: Vec<String>,
    registered_name: String,
    handler: String,
    provenance_line: Option<u64>,
    arg_reads: Vec<Fact>,
    downstream_arg_reads: Vec<Fact>,
    rejects: Vec<RejectFact>,
    delegates: Vec<String>,
    request_types: Vec<String>,
    response_serializers: Vec<String>,
    dependencies: Vec<DependencyFact>,
    tdlib_validation: Vec<TdValidationFact>,
    /// Per-method completeness attestation (Stage 1.3):
    /// handler dump succeeded and the transitive delegate
    /// closure is fully resolved (no unresolved, no
    /// dump-failed delegates, global fixpoint closed).
    handler_dump_ok: bool,
    closure_closed: bool,
    unresolved_delegates: Vec<String>,
}

/// One explicit TDLib-side reject recorded inside a bounded
/// validation function (promise.set_error(code, "message")).
#[derive(Serialize, Clone, Debug)]
struct TdReject {
    line: u64,
    code: Option<i64>,
    message: String,
}

/// Bounded TDLib-side validation provenance for one TL
/// constructor class: the Requests::on_request entry line and
/// the DialogParticipantManager function whose explicit
/// set_error rejects are recorded. Text-scanned from pinned
/// td sources (brace counting); provenance only - no verdict
/// is derived from these facts yet.
#[derive(Serialize, Clone, Debug)]
struct TdValidationFact {
    tl_ctor: String,
    td_function: String,
    source_file: String,
    requests_line: Option<u64>,
    rejects: Vec<TdReject>,
    /// One-hop-deep validation functions reached from
    /// td_function's Channel branches (text-scanned rejects).
    deeper: Vec<TdDeeperFact>,
}

/// A one-hop-deeper validation function in the same bounded
/// class (set_channel_participant_status for both ctors).
#[derive(Serialize, Clone, Debug)]
struct TdDeeperFact {
    td_function: String,
    source_file: String,
    rejects: Vec<TdReject>,
}

/// Bounded TDLib validation census for the chat-member ban
/// class: td_api::banChatMember -> ban_dialog_participant and
/// td_api::setChatMemberStatus -> set_dialog_participant_status
/// (DialogParticipantManager). Extracts explicit
/// promise.set_error(code, "message") rejects from each
/// function body in the pinned td sources.
fn td_validation_facts(server: &Path) -> Vec<TdValidationFact> {
    fn brace_span(text: &str, start: usize) -> usize {
        let mut depth = 0i32;
        let mut started = false;
        for (i, ch) in text[start..].char_indices() {
            match ch {
                '{' => {
                    depth += 1;
                    started = true;
                }
                '}' => {
                    depth -= 1;
                    if started && depth == 0 {
                        return start + i;
                    }
                }
                _ => {}
            }
        }
        text.len()
    }
    fn line_of(text: &str, byte: usize) -> u64 {
        text[..byte.min(text.len())].matches('\n').count() as u64 + 1
    }
    let dpm_rel = "td/td/telegram/DialogParticipantManager.cpp";
    let requests_rel = "td/td/telegram/Requests.cpp";
    let dpm_text = std::fs::read_to_string(server.join(dpm_rel)).unwrap_or_default();
    let requests_text = std::fs::read_to_string(server.join(requests_rel)).unwrap_or_default();
    let mm_rel = "td/td/telegram/MessagesManager.cpp";
    let mm_text = std::fs::read_to_string(server.join(mm_rel)).unwrap_or_default();
    let ftm_rel = "td/td/telegram/ForumTopicManager.cpp";
    let ftm_text = std::fs::read_to_string(server.join(ftm_rel)).unwrap_or_default();
    let dm_rel = "td/td/telegram/DialogManager.cpp";
    let dm_text = std::fs::read_to_string(server.join(dm_rel)).unwrap_or_default();
    let dil_rel = "td/td/telegram/DialogInviteLinkManager.cpp";
    let dil_text = std::fs::read_to_string(server.join(dil_rel)).unwrap_or_default();
    let pay_rel = "td/td/telegram/Payments.cpp";
    let pay_text = std::fs::read_to_string(server.join(pay_rel)).unwrap_or_default();
    let cq_rel = "td/td/telegram/CallbackQueriesManager.cpp";
    let cq_text = std::fs::read_to_string(server.join(cq_rel)).unwrap_or_default();
    let sm_rel = "td/td/telegram/StoryManager.cpp";
    let sm_text = std::fs::read_to_string(server.join(sm_rel)).unwrap_or_default();
    let bc_rel = "td/td/telegram/BusinessConnectionManager.cpp";
    let bc_text = std::fs::read_to_string(server.join(bc_rel)).unwrap_or_default();
    let sg_rel = "td/td/telegram/StarGiftManager.cpp";
    let sg_text = std::fs::read_to_string(server.join(sg_rel)).unwrap_or_default();
    let stm_rel = "td/td/telegram/StarManager.cpp";
    let stm_text = std::fs::read_to_string(server.join(stm_rel)).unwrap_or_default();
    let prem_rel = "td/td/telegram/Premium.cpp";
    let prem_text = std::fs::read_to_string(server.join(prem_rel)).unwrap_or_default();
    // (tl_ctor, td_function, Requests anchor, source text, is_ban_class)
    // (tl_ctor, td_function, Requests anchor, source file,
    // with_deeper) - deeper hops are traced for the ban class
    // only; edit class validates message state (recorded
    // provenance, no dialog operational credit beyond the
    // existing server-gate evidence); checklist/widget-data
    // edit paths go through other actors (Requests.cpp
    // EditMessageChecklistRequest, WidgetManager) and are
    // outside this bounded class.
    let classes: [(&str, &str, &str, &str, bool); 49] = [
        ("banChatMember", "DialogParticipantManager::ban_dialog_participant", "const td_api::banChatMember &request", dpm_rel, true),
        ("setChatMemberStatus", "DialogParticipantManager::set_dialog_participant_status", "td_api::setChatMemberStatus &request", dpm_rel, true),
        ("sendMessage", "MessagesManager::send_message", "td_api::sendMessage &request", mm_rel, false),
        ("sendMessageAlbum", "MessagesManager::send_message_group", "td_api::sendMessageAlbum &request", mm_rel, false),
        ("editMessageText", "MessagesManager::edit_message_text", "td_api::editMessageText &request", mm_rel, false),
        ("editMessageCaption", "MessagesManager::edit_message_caption", "td_api::editMessageCaption &request", mm_rel, false),
        ("editMessageMedia", "MessagesManager::edit_message_media", "td_api::editMessageMedia &request", mm_rel, false),
        ("editMessageLiveLocation", "MessagesManager::edit_message_live_location", "td_api::editMessageLiveLocation &request", mm_rel, false),
        ("editMessageReplyMarkup", "MessagesManager::edit_message_reply_markup", "td_api::editMessageReplyMarkup &request", mm_rel, false),
        ("deleteMessages", "MessagesManager::delete_messages", "const td_api::deleteMessages &request", mm_rel, false),
        ("forwardMessages", "MessagesManager::forward_messages", "td_api::forwardMessages &request", mm_rel, false),
        ("pinChatMessage", "MessagesManager::pin_dialog_message", "const td_api::pinChatMessage &request", mm_rel, false),
        ("unpinChatMessage", "MessagesManager::pin_dialog_message", "const td_api::unpinChatMessage &request", mm_rel, false),
        ("unpinAllChatMessages", "MessagesManager::unpin_all_dialog_messages", "const td_api::unpinAllChatMessages &request", mm_rel, false),
        ("unpinAllForumTopicMessages", "MessagesManager::unpin_all_dialog_messages", "const td_api::unpinAllForumTopicMessages &request", mm_rel, false),
        ("createForumTopic", "ForumTopicManager::create_forum_topic", "td_api::createForumTopic &request", ftm_rel, false),
        ("editForumTopic", "ForumTopicManager::edit_forum_topic", "td_api::editForumTopic &request", ftm_rel, false),
        ("toggleForumTopicIsClosed", "ForumTopicManager::toggle_forum_topic_is_closed", "const td_api::toggleForumTopicIsClosed &request", ftm_rel, false),
        ("toggleGeneralForumTopicIsHidden", "ForumTopicManager::toggle_forum_topic_is_hidden", "const td_api::toggleGeneralForumTopicIsHidden &request", ftm_rel, false),
        ("deleteForumTopic", "ForumTopicManager::delete_forum_topic", "const td_api::deleteForumTopic &request", ftm_rel, false),
        ("setChatTitle", "DialogManager::set_dialog_title", "td_api::setChatTitle &request", dm_rel, false),
        ("setChatPhoto", "DialogManager::set_dialog_photo", "const td_api::setChatPhoto &request", dm_rel, false),
        ("setChatDescription", "DialogManager::set_dialog_description", "td_api::setChatDescription &request", dm_rel, false),
        ("setChatPermissions", "DialogManager::set_dialog_permissions", "const td_api::setChatPermissions &request", dm_rel, false),
        ("leaveChat", "DialogParticipantManager::set_dialog_participant_status", "const td_api::leaveChat &request", dpm_rel, true),
        ("createChatInviteLink", "DialogInviteLinkManager::export_dialog_invite_link", "td_api::createChatInviteLink &request", dil_rel, false),
        ("createChatSubscriptionInviteLink", "DialogInviteLinkManager::export_dialog_invite_link", "td_api::createChatSubscriptionInviteLink &request", dil_rel, false),
        ("replacePrimaryChatInviteLink", "DialogInviteLinkManager::export_dialog_invite_link", "const td_api::replacePrimaryChatInviteLink &request", dil_rel, false),
        ("editChatInviteLink", "DialogInviteLinkManager::edit_dialog_invite_link", "td_api::editChatInviteLink &request", dil_rel, false),
        ("editChatSubscriptionInviteLink", "DialogInviteLinkManager::edit_dialog_invite_link", "td_api::editChatSubscriptionInviteLink &request", dil_rel, false),
        ("revokeChatInviteLink", "DialogInviteLinkManager::revoke_dialog_invite_link", "td_api::revokeChatInviteLink &request", dil_rel, false),
        ("answerCallbackQuery", "CallbackQueriesManager::answer_callback_query", "td_api::answerCallbackQuery &request", cq_rel, false),
        ("answerShippingQuery", "answer_shipping_query", "td_api::answerShippingQuery &request", pay_rel, false),
        ("answerPreCheckoutQuery", "answer_pre_checkout_query", "td_api::answerPreCheckoutQuery &request", pay_rel, false),
        ("postStory", "StoryManager::send_story", "td_api::postStory &request", sm_rel, false),
        ("editBusinessStory", "StoryManager::edit_business_story", "td_api::editBusinessStory &request", sm_rel, false),
        ("deleteBusinessStory", "BusinessConnectionManager::delete_business_story", "td_api::deleteBusinessStory &request", bc_rel, false),
        ("sendGift", "StarGiftManager::send_gift", "td_api::sendGift &request", sg_rel, false),
        ("refundStarPayment", "StarManager::refund_star_payment", "td_api::refundStarPayment &request", stm_rel, false),
        ("editUserStarSubscription", "StarManager::edit_user_star_subscription", "td_api::editUserStarSubscription &request", stm_rel, false),
        ("giftPremiumWithStars", "gift_premium_with_stars", "td_api::giftPremiumWithStars &request", prem_rel, false),
        ("setBusinessAccountName", "BusinessConnectionManager::set_business_name", "td_api::setBusinessAccountName &request", bc_rel, false),
        ("setBusinessAccountBio", "BusinessConnectionManager::set_business_about", "td_api::setBusinessAccountBio &request", bc_rel, false),
        ("setBusinessAccountUsername", "BusinessConnectionManager::set_business_username", "td_api::setBusinessAccountUsername &request", bc_rel, false),
        ("setBusinessAccountGiftSettings", "BusinessConnectionManager::set_business_gift_settings", "td_api::setBusinessAccountGiftSettings &request", bc_rel, false),
        ("getBusinessAccountStarAmount", "BusinessConnectionManager::get_business_star_status", "td_api::getBusinessAccountStarAmount &request", bc_rel, false),
        ("transferBusinessAccountStars", "BusinessConnectionManager::transfer_business_stars", "td_api::transferBusinessAccountStars &request", bc_rel, false),
        ("readBusinessMessage", "BusinessConnectionManager::read_business_message", "td_api::readBusinessMessage &request", bc_rel, false),
        ("deleteBusinessMessages", "BusinessConnectionManager::delete_business_messages", "td_api::deleteBusinessMessages &request", bc_rel, false),
    ];
    fn scan_rejects(text: &str, func: &str) -> Option<Vec<TdReject>> {
        let fpos = text.find(&format!("{func}("))?;
        let end = brace_span(text, fpos);
        let body = &text[fpos..end];
        let needles = [".set_error(", "Status::Error("];
        let mut rejects = Vec::new();
        let mut search = 0usize;
        while let Some((rel, needle)) = needles
            .iter()
            .filter_map(|n| body[search..].find(n).map(|r| (r, *n)))
            .min_by_key(|(r, _)| *r)
        {
            let abs = fpos + search + rel;
            let rest = &text[abs + needle.len()..];
            let mut code: Option<i64> = None;
            let mut message = String::new();
            if let Some(comma) = rest.find(',') {
                code = rest[..comma].trim().parse::<i64>().ok();
                let after = rest[comma + 1..].trim_start();
                if let Some(q1) = after.find('"') {
                    if let Some(q2) = after[q1 + 1..].find('"') {
                        message = after[q1 + 1..q1 + 1 + q2].to_string();
                    }
                }
            }
            // Only literal-code rejects are recorded; error
            // forwarding (set_error(other_error)) is not a
            // local validation rejection.
            if code.is_some() {
                rejects.push(TdReject { line: line_of(text, abs), code, message });
            }
            search += rel + needle.len();
        }
        Some(rejects)
    }
    /// Scan a nested ResultHandler class's send() method for
    /// literal rejects. These handlers are the terminal RPC
    /// dispatch for the ban class (channels_editAdmin /
    /// channels_editBanned): pinned bodies contain no
    /// literal set_error - errors arrive via on_error
    /// forwarding - so the trace terminates here with an
    /// empty reject list, recorded as proven boundary.
    fn scan_nested_send(text: &str, class: &str) -> Option<Vec<TdReject>> {
        let cpos = text.find(&format!("class {class}"))?;
        let cend = brace_span(text, cpos);
        let class_body = &text[cpos..cend];
        let spos_rel = class_body.find("void send(")?;
        let spos = cpos + spos_rel;
        let send_end = brace_span(text, spos);
        let body = &text[spos..send_end];
        let needle = ".set_error(";
        let mut rejects = Vec::new();
        let mut search = 0usize;
        while let Some(rel) = body[search..].find(needle) {
            let abs = spos + search + rel;
            let rest = &text[abs + needle.len()..];
            let mut code: Option<i64> = None;
            let mut message = String::new();
            if let Some(comma) = rest.find(',') {
                code = rest[..comma].trim().parse::<i64>().ok();
                let after = rest[comma + 1..].trim_start();
                if let Some(q1) = after.find('"') {
                    if let Some(q2) = after[q1 + 1..].find('"') {
                        message = after[q1 + 1..q1 + 1 + q2].to_string();
                    }
                }
            }
            if code.is_some() {
                rejects.push(TdReject { line: line_of(text, abs), code, message });
            }
            search += rel + needle.len();
        }
        Some(rejects)
    }
    // Deeper hops reached from both classes' Channel
    // branches: set_channel_participant_status (direct),
    // then its impl and restrict_channel_participant.
    let deeper: Vec<TdDeeperFact> = [
        "DialogParticipantManager::set_channel_participant_status",
        "DialogParticipantManager::set_channel_participant_status_impl",
        "DialogParticipantManager::restrict_channel_participant",
    ]
    .iter()
    .filter_map(|func| {
        scan_rejects(&dpm_text, func).map(|rejects| TdDeeperFact {
            td_function: func.to_string(),
            source_file: dpm_rel.to_string(),
            rejects,
        })
    })
    .collect();
    let mut deeper = deeper;
    for cls in ["EditChannelAdminQuery", "EditChannelBannedQuery"] {
        if let Some(rejects) = scan_nested_send(&dpm_text, cls) {
            deeper.push(TdDeeperFact {
                td_function: format!("{cls}::send"),
                source_file: dpm_rel.to_string(),
                rejects,
            });
        }
    }
    let mut out = Vec::new();
    for (ctor, func, req_anchor, file_rel, with_deeper) in classes {
        let text = if file_rel == mm_rel {
            &mm_text
        } else if file_rel == ftm_rel {
            &ftm_text
        } else if file_rel == dm_rel {
            &dm_text
        } else if file_rel == dil_rel {
            &dil_text
        } else if file_rel == pay_rel {
            &pay_text
        } else if file_rel == cq_rel {
            &cq_text
        } else if file_rel == sm_rel {
            &sm_text
        } else if file_rel == bc_rel {
            &bc_text
        } else if file_rel == sg_rel {
            &sg_text
        } else if file_rel == stm_rel {
            &stm_text
        } else if file_rel == prem_rel {
            &prem_text
        } else {
            &dpm_text
        };
        let Some(rejects) = scan_rejects(text, func) else { continue };
        let requests_line = requests_text.find(req_anchor).map(|pos| line_of(&requests_text, pos));
        let class_deeper = if with_deeper {
            deeper.clone()
        } else if ctor == "giftPremiumWithStars" {
            // Deeper hop: check_payment_amount validates the
            // star amount (literal rejects in Premium.cpp).
            match scan_rejects(&prem_text, "check_payment_amount") {
                Some(arejects) => vec![TdDeeperFact {
                    td_function: "check_payment_amount".to_string(),
                    source_file: prem_rel.to_string(),
                    rejects: arejects,
                }],
                None => Vec::new(),
            }
        } else if matches!(ctor, "createChatInviteLink" | "createChatSubscriptionInviteLink" | "replacePrimaryChatInviteLink") {
            match scan_rejects(&dil_text, "DialogInviteLinkManager::export_dialog_invite_link_impl") {
                Some(irejects) => vec![TdDeeperFact {
                    td_function: "DialogInviteLinkManager::export_dialog_invite_link_impl".to_string(),
                    source_file: dil_rel.to_string(),
                    rejects: irejects,
                }],
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        out.push(TdValidationFact {
            tl_ctor: ctor.to_string(),
            td_function: func.to_string(),
            source_file: file_rel.to_string(),
            requests_line,
            rejects,
            deeper: class_deeper,
        });
    }
    out
}

#[derive(Serialize, Clone)]
struct HelperFact {
    name: String,
    kind: String,
    patterns: Vec<String>,
}

#[derive(Serialize, Clone)]
struct SerializerField {
    key: String,
    line: Option<u64>,
    conditions: Vec<u64>,
    const_value: Option<String>,
    via: String,
}

#[derive(Serialize, Clone)]
struct SerializerFact {
    class: String,
    store_kind: String,
    fields: Vec<SerializerField>,
}

#[derive(Serialize, Clone, Debug)]
struct TlField {
    name: String,
    ty: String,
}

#[derive(Serialize, Clone, Debug)]
struct TlConstructor {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    result: String,
    fields: Vec<TlField>,
    line: u64,
}

/// Parse td_api.tl constructors: `name[#id] field:type ... = Result;`
/// (flags:# and ?-optional markers preserved in raw type strings;
/// the constructor `#id` is preserved as provenance). Malformed lines
/// (bad field tokens, duplicate field names, non-hex ids, empty
/// results) are skipped whole rather than partially minted.
fn tl_constructors(path: &Path) -> Vec<TlConstructor> {
    let Ok(text) = std::fs::read_to_string(path) else { return vec![] };
    let mut out = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        // TL types never contain `//`: a trailing comment is not data.
        let line = match line.find("//") {
            Some(pos) => &line[..pos],
            None => line,
        }
        .trim();
        if line.is_empty() || line.starts_with("-") {
            continue;
        }
        let Some(eq) = line.find(" = ") else { continue };
        if !line.ends_with(';') {
            continue;
        }
        let (lhs, rhs) = line.split_at(eq);
        let result = rhs[3..].trim().trim_end_matches(';').trim().to_string();
        if result.is_empty() {
            continue;
        }
        let mut toks = lhs.split_whitespace();
        let Some(first) = toks.next() else { continue };
        if !first.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            continue;
        }
        let (name, id) = match first.split_once('#') {
            Some((name, id)) => {
                if name.is_empty()
                    || id.is_empty()
                    || !id.chars().all(|c| c.is_ascii_hexdigit())
                {
                    continue;
                }
                (name.to_string(), Some(id.to_string()))
            }
            None => (first.to_string(), None),
        };
        if !is_identifier(&name) {
            continue;
        }
        // Result is a single type token, except the generic header form
        // `Vector t` on the vector primitive declaration itself.
        let result_toks: Vec<&str> = result.split_whitespace().collect();
        let result_ok = if name == "vector" {
            result_toks.len() == 2 && result_toks[0] == "Vector"
        } else {
            result_toks.len() == 1
                && result_toks[0]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '<' | '>'))
        };
        if !result_ok {
            continue;
        }
        let mut fields: Vec<TlField> = Vec::new();
        let mut generic_params: Vec<String> = Vec::new();
        let mut malformed = false;
        for tok in toks {
            // Synthetic flags field carries no field semantics anywhere.
            if tok == "flags:#" {
                continue;
            }
            // Bare header markers are only legitimate on the known
            // primitive/generic header declarations, never as stray
            // tokens inside an ordinary constructor.
            if name == "vector" {
                if tok == "#" || tok == "[" || tok == "]" || generic_params.iter().any(|p| p == tok) {
                    continue;
                }
                if tok.starts_with('{') {
                    let valid = tok.ends_with('}')
                        && tok[1..tok.len() - 1]
                            .split_once(':')
                            .is_some_and(|(p, ty)| {
                                is_identifier(p.trim())
                                    && !ty.trim().is_empty()
                                    && ty.trim().chars().all(|c| {
                                        c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '<' | '>')
                                    })
                            });
                    if !valid {
                        malformed = true;
                        break;
                    }
                    generic_params.push(tok[1..tok.len() - 1].split(':').next().unwrap().trim().to_string());
                    continue;
                }
            }
            if (name == "double" || name == "string") && tok == "?" {
                continue;
            }
            let Some((fname, fty)) = tok.split_once(':') else {
                malformed = true;
                break;
            };
            let type_ok = !fty.is_empty()
                && !fty.contains(':')
                && fty.chars().all(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '<' | '>' | '?' | ',')
                });
            if !is_identifier(fname) || !type_ok || fields.iter().any(|f| f.name == fname) {
                malformed = true;
                break;
            }
            fields.push(TlField { name: fname.to_string(), ty: fty.to_string() });
        }
        if malformed {
            continue;
        }
        out.push(TlConstructor { name, id, result, fields, line: idx as u64 + 1 });
    }
    out
}

#[derive(Serialize)]
struct ObservedIr {
    source: BTreeMap<String, String>,
    consts: BTreeMap<String, i64>,
    helpers: Vec<HelperFact>,
    methods: Vec<MethodFact>,
    serializers: Vec<SerializerFact>,
    tl_constructors: Vec<TlConstructor>,
    diagnostics: Vec<String>,
}

// ---------- extraction stages ----------

fn inventory_from_objs(
    objs: &[Value],
    line_of: &dyn Fn(&Value) -> Option<u64>,
) -> Vec<(String, String, Option<u64>)> {
    let arr = Value::Array(objs.to_vec());
    let mut nodes = Vec::new();
    walk(&arr, &mut nodes);
    let mut pairs = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for n in nodes {
        if !matches!(kind(n), "CXXMemberCallExpr" | "CallExpr") {
            continue;
        }
        let mut sub = Vec::new();
        walk(n, &mut sub);
        let method = sub.iter().find(|x| kind(x) == "StringLiteral").and_then(|s| str_lit(s));
        let handler = sub
            .iter()
            .filter(|x| kind(x) == "DeclRefExpr")
            .filter_map(|x| decl_ref_name(x))
            .find(|name| name.starts_with("process_"));
        if let (Some(m), Some(h)) = (method, handler) {
            if seen.insert(m.clone()) {
                pairs.push((m, h, line_of(n)));
            }
        }
    }
    pairs.sort();
    pairs
}

fn inventory(ctx: &Ctx) -> Result<Vec<(String, String, Option<u64>)>, String> {
    let objs = ctx.dump("Client::init_methods")?;
    Ok(inventory_from_objs(&objs, &|v| ctx.line_at(v)))
}

/// Exact identifier-token membership in a qualType string:
/// `Slice` matches `td::Slice`/`Slice`/`Slice &` but not
/// `SliceBuilder`/`MutableSlice`.
fn sig_has_token(sig: &str, name: &str) -> bool {
    sig.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|t| t == name)
}

/// Token-aware Query-type test: true when some
/// identifier token of the qualType is exactly `Query` or a
/// `PromisedQueryPtr` spelling. Prevents substring accidents
/// like `InputInlineQueryResult` classifying as Query.
fn is_query_type(qt: &str) -> bool {
    sig_has_token(qt, "Query") || sig_has_token(qt, "PromisedQueryPtr")
}

/// Extract td_api type names from a qualType string.
/// Primary path: `td_api::<Name>` occurrences (clang >= 19
/// fully-qualified spelling). Fallback: clang-18 prints
/// unqualified spellings inside the td namespace
/// (`object_ptr<sendMessage>`), so when no `td_api::`
/// occurs, parse the outermost `object_ptr<...>` content
/// and take its final `::` segment. Bare capitalized
/// single-token types (downcast targets) also accepted.
fn td_api_type_names(qt: &str) -> Vec<String> {
    // Wrapper/namespace/scalar tokens that are never td_api
    // type names themselves (object_ptr<vector<sendMessage>>
    // must yield sendMessage, not vector).
    const JUNK: &[&str] = &[
        "object_ptr", "unique_ptr", "vector", "array", "Result", "result", "td", "td_api",
        "std", "String", "JsonValue", "Object", "Function", "T", "Unit", "const", "void",
        "Promise", "try_result", "function", "unsigned", "signed", "lambda", "auto",
        "PromisedQueryPtr",
    ];
    const BARE_SCALARS: &[&str] = &[
        "int64", "int53", "int32", "int", "long", "double", "float", "string", "bool",
        "bytes", "Slice", "Unit", "object_ptr",
    ];
    let mut out: Vec<String> = Vec::new();
    // Qualified spelling present: never fall through to the
    // bare token scan (a junk-filtered qualified name such as
    // td::Promise<td::td_api::Object> must yield [], not
    // resurrect the wrapper token Promise).
    if qt.contains("td_api::") {
        let mut search = 0usize;
        while let Some(pos) = qt[search..].find("td_api::") {
        let abs = search + pos;
        // Boundary check: the character before `td_api` must not be an
        // identifier character (rejects `xtd_api::Foo`), while `::`,
        // `<`, whitespace etc. start a real qualification.
        let prev_ok = abs == 0 || {
            let prev = qt[..abs].chars().next_back().unwrap();
            !(prev.is_ascii_alphanumeric() || prev == '_')
        };
        if !prev_ok {
            search = abs + "td_api::".len();
            continue;
        }
        let rest = &qt[abs + "td_api::".len()..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty()
            && !JUNK.contains(&name.as_str())
            && !BARE_SCALARS.contains(&name.as_str())
            && !out.contains(&name)
        {
            out.push(name);
        }
            search = abs + "td_api::".len();
        }
        return out;
    }
    // Function-type qualTypes embed parameter lists and
    // lambda location annotations ("bool (*)(X &, const
    // (lambda at /path/File.cpp:1:1) &)"): the bare type core
    // never contains '(', so truncate there (path components
    // must never become tokens - the IR must not depend on
    // the checkout path).
    let qt = match qt.find('(') {
        Some(pos) => &qt[..pos],
        None => qt,
    };
    // No qualified spelling: scan all identifier tokens and
    // drop wrappers/scalars (handles object_ptr<X>,
    // object_ptr<vector<X>>, Result<X>, bare X uniformly).
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        if !cur.is_empty()
            && cur.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && !JUNK.contains(&cur.as_str())
            && !BARE_SCALARS.contains(&cur.as_str())
            && !out.contains(cur)
        {
            out.push(cur.clone());
        }
        cur.clear();
    };
    for c in qt.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            cur.push(c);
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

fn normalize_type_sig(qt: &str) -> String {
    // Strip Clang lambda location annotations
    // ("(lambda at /checkout/path/File.cpp:LL:CC)") so
    // type signatures never embed checkout paths (the IR
    // must be reproducible across checkout locations).
    let mut s = qt.to_string();
    while let Some(pos) = s.find("(lambda") {
        match s[pos..].find(')') {
            Some(off) => {
                s.replace_range(pos..=pos + off, "");
            }
            None => {
                s.truncate(pos);
                break;
            }
        }
    }
    s.replace("const ", "")
        .replace('&', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("")
}

fn classify_from_objs(objs: &[Value], name: &str) -> Vec<HelperFact> {
    let arr = Value::Array(objs.to_vec());
    let mut all_nodes = Vec::new();
    walk(&arr, &mut all_nodes);
    // Scope to definition bodies of this helper name, grouped by
    // signature arity (ParmVarDecl count): overloads with the
    // same spelling classify independently (name-only keying
    // would merge distinct contracts).
    // Group by (arity, first-parameter type family): same-arity
    // overloads distinguished by the first parameter's type
    // (Query* vs JsonValue&& vs Slice vs JsonObject&) are
    // distinct contracts and must not merge.
    let mut by_sig: BTreeMap<(usize, String, String), Vec<&Value>> = BTreeMap::new();
    for n in &all_nodes {
        if kind(n) == "CXXMethodDecl"
            && n.get("name").and_then(|v| v.as_str()) == Some(name)
            && n.get("inner").and_then(|i| i.as_array()).is_some_and(|a| {
                a.iter().any(|c| kind(c) == "CompoundStmt")
            })
        {
            let inner = n.get("inner").and_then(|i| i.as_array());
            let arity = inner
                .map(|a| a.iter().filter(|c| kind(c) == "ParmVarDecl").count())
                .unwrap_or(0);
            let family = inner
                .and_then(|a| {
                    a.iter()
                        .find(|c| kind(c) == "ParmVarDecl")
                        .and_then(|p| p.get("type"))
                        .and_then(|t| t.get("qualType"))
                        .and_then(|q| q.as_str())
                        .map(|q| first_param_family(q).to_string())
                })
                .unwrap_or_else(|| "none".to_string());
            let typesig: String = inner
                .map(|a| {
                    a.iter()
                        .filter(|c| kind(c) == "ParmVarDecl")
                        .filter_map(|pp| pp.get("type").and_then(|t| t.get("qualType")).and_then(|q| q.as_str()))
                        .map(normalize_type_sig)
                        .collect::<Vec<_>>()
                        .join("+")
                })
                .unwrap_or_default();
            by_sig.entry((arity, family, typesig)).or_default().push(n);
        }
    }
    let by_arity: BTreeMap<usize, Vec<&Value>> = by_sig
        .iter()
        .map(|((arity, _, _), decls)| (*arity, decls.clone()))
        .collect();
    let _ = &by_arity;
    if by_sig.is_empty() {
        return vec![HelperFact { name: name.into(), kind: "no-definition".into(), patterns: vec![] }];
    }
    // Effective groups: (arity,family) collisions with 2..=4
    // distinct typesigs are true source overload sets and keep
    // the full typesig in the key. Larger clouds are template
    // instantiation sites (get_array<T>...) and merge by
    // (arity,family), as before typesig keying.
    let mut merged: BTreeMap<(usize, String, String), Vec<&Value>> = BTreeMap::new();
    {
        let mut counts: BTreeMap<(usize, String), usize> = BTreeMap::new();
        for (arity, family, _) in by_sig.keys() {
            *counts.entry((*arity, family.clone())).or_insert(0) += 1;
        }
        for ((arity, family, typesig), decls) in &by_sig {
            let n = counts.get(&(*arity, family.clone())).copied().unwrap_or(1);
            let eff_typesig = if (2..=4).contains(&n) { typesig.clone() } else { String::new() };
            merged.entry((*arity, family.clone(), eff_typesig)).or_default().extend(decls.iter().copied());
        }
    }
    let multi = merged.len() > 1;
    let mut out = Vec::new();
    for ((arity, family, typesig), decls) in &merged {
        let mut nodes = Vec::new();
        for d in decls {
            walk(d, &mut nodes);
        }
        let mut patterns: Vec<String> = Vec::new();
        let mut has = |label: &str, cond: bool, patterns: &mut Vec<String>| {
            if cond {
                patterns.push(label.to_string());
            }
        };
        let any_callee = |pred: &dyn Fn(&str) -> bool| {
            nodes.iter().any(|n| {
                matches!(kind(n), "CallExpr" | "CXXMemberCallExpr" | "CXXConstructExpr")
                    && callee_name(n).is_some_and(|c| pred(&c))
            })
        };
        has("clamp", any_callee(&|c| c == "clamp"), &mut patterns);
        has("status-error", any_callee(&|c| c.contains("Error")), &mut patterns);
        has("empty-check", nodes.iter().any(|n| kind(n) == "MemberExpr" && n.get("name").and_then(|s| s.as_str()) == Some("empty")), &mut patterns);
        has("to-integer", any_callee(&|c| c.contains("to_integer")), &mut patterns);
        has("to-double", any_callee(&|c| c.contains("to_double")), &mut patterns);
        has("json-decode", any_callee(&|c| c.contains("json") || c.contains("Json") || c.starts_with("get_optional") || c.starts_with("get_required")), &mut patterns);
        has("bool-literals", nodes.iter().any(|n| kind(n) == "StringLiteral" && str_lit(n).as_deref() == Some("true")), &mut patterns);
        let kind = if patterns.contains(&"clamp".to_string()) {
            "clamp"
        } else if name.starts_with("get_input_") && patterns.contains(&"json-decode".to_string()) {
            "delegate-parser"
        } else if patterns.contains(&"status-error".to_string()) && patterns.contains(&"empty-check".to_string()) {
            "reject-if-empty"
        } else if patterns.contains(&"status-error".to_string()) {
            "reject"
        } else if patterns.contains(&"empty-check".to_string()) {
            "default-if-empty"
        } else if patterns.contains(&"bool-literals".to_string()) {
            "coerce-bool"
        } else {
            "delegate-or-unknown"
        };
        let key = if !multi {
            name.to_string()
        } else if !typesig.is_empty() {
            format!("{name}/{arity}:{family}:{typesig}")
        } else {
            format!("{name}/{arity}:{family}")
        };
        out.push(HelperFact { name: key, kind: kind.into(), patterns });
    }
    out
}

fn classify_helper(ctx: &Ctx, name: &str, diagnostics: &mut Vec<String>) -> Vec<HelperFact> {
    let filter = format!("Client::{name}");
    let objs = match ctx.dump(&filter) {
        Ok(o) => o,
        Err(e) => {
            diagnostics.push(format!("helper {name}: dump failed: {e}"));
            return vec![HelperFact { name: name.into(), kind: "dump-failed".into(), patterns: vec![] }];
        }
    };
    let facts = classify_from_objs(&objs, name);
    for f in &facts {
        if f.kind == "no-definition" {
            diagnostics.push(format!("helper {name}: definition body not found in dump"));
        } else if f.kind == "delegate-or-unknown" {
            diagnostics.push(format!("helper {}: classification undetermined (patterns={:?})", f.name, f.patterns));
        }
    }
    facts
}

fn discover_helpers(client_h: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(client_h) else { return vec![] };
    let mut out = BTreeSet::new();
    for tok in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        if (tok.starts_with("get_") || tok.starts_with("check_") || tok.starts_with("do_") || tok == "to_bool")
            && tok.len() > 3
            && text.contains(&format!("{tok}("))
        {
            out.insert(tok.to_string());
        }
    }
    out.into_iter().collect()
}

fn numeric_limits_bound(a: &Value) -> Option<String> {
    // Detect a pure numeric_limits<T>::min/max/lowest() argument: after
    // stripping single-child wrappers, a nullary CallExpr whose callee is
    // a DeclRef named min/max/lowest with a nullary function type whose
    // return type is integral. The return type is the width binding and
    // is preserved in the repr (`unbounded-min:int`). Variables merely
    // named min/max, floating-point limits (min() is the smallest
    // positive normalized value, not unbounded), non-nullary calls and
    // composite expressions are NOT bounds.
    fn unwrap<'a>(mut cur: &'a Value) -> &'a Value {
        loop {
            if !matches!(
                kind(cur),
                "ImplicitCastExpr" | "CXXDefaultArgExpr" | "ExprWithCleanups" | "MaterializeTemporaryExpr"
            ) {
                return cur;
            }
            match cur.get("inner").and_then(|i| i.as_array()) {
                Some(items) if items.len() == 1 => cur = &items[0],
                _ => return cur,
            }
        }
    }
    let call = unwrap(a);
    if kind(call) != "CallExpr" {
        return None;
    }
    let inner = call.get("inner")?.as_array()?;
    if inner.len() != 1 {
        return None;
    }
    let callee = unwrap(&inner[0]);
    if kind(callee) != "DeclRefExpr" {
        return None;
    }
    let name = decl_ref_name(callee)?;
    let dir = match name.as_str() {
        "min" | "lowest" => "min",
        "max" => "max",
        _ => return None,
    };
    let qual = callee.get("type")?.get("qualType")?.as_str()?;
    let (ret, params) = qual.split_once('(')?;
    let params = params.split(')').next()?.trim();
    if !params.is_empty() {
        return None;
    }
    let ret = ret
        .trim()
        .strip_prefix("const ")
        .unwrap_or(ret.trim())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let base = ret.rsplit("::").next().unwrap_or(&ret);
    const INTEGRAL: &[&str] = &[
        "char", "signed char", "unsigned char", "wchar_t", "char16_t", "char32_t",
        "short", "short int", "signed short", "signed short int", "unsigned short",
        "unsigned short int", "int", "signed int", "int32_t", "int32", "unsigned",
        "unsigned int", "uint32_t", "uint32", "long", "long int", "signed long",
        "signed long int", "unsigned long", "unsigned long int", "long long",
        "long long int", "signed long long", "signed long long int", "int64_t",
        "int64", "unsigned long long", "unsigned long long int", "uint64_t", "uint64",
        "size_t",
    ];
    if !INTEGRAL.contains(&base) {
        return None;
    }
    Some(format!("unbounded-{dir}:{ret}"))
}

fn call_args(
    n: &Value,
    consts: &BTreeMap<String, i64>,
) -> Vec<String> {
    let inner: Vec<&Value> = n
        .get("inner")
        .and_then(|i| i.as_array())
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    inner
        .iter()
        .skip(1)
        .map(|a| {
            if let Some(bound) = numeric_limits_bound(a) {
                return bound;
            }
            let r = arg_repr(a);
            resolve_arg_repr(&r, consts)
        })
        .collect()
}

fn call_field_literal(n: &Value) -> Option<String> {
    let inner: Vec<&Value> = n
        .get("inner")
        .and_then(|i| i.as_array())
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    inner.iter().skip(1).find_map(|a| {
        let mut sub = Vec::new();
        walk(a, &mut sub);
        sub.iter()
            .find(|x| kind(x) == "StringLiteral")
            .and_then(|s| str_lit(s))
        .filter(|x| !x.is_empty())
    })
}

/// Find a presence guard in an IfStmt condition: returns
/// (field, base_kind, negated) for the first `has_arg(f)` call or
/// `arg(f).empty()` call found, tracking `!` parity through unary
/// negation and transparent wrappers. The empty() call is the OUTER
/// call in Clang dumps (`arg(...).empty()`), so detection looks at
/// the receiver of empty(), not inside arg().
fn find_presence_guard(node: &Value, negated: bool) -> Option<(String, String, bool)> {
    match kind(node) {
        "UnaryOperator"
            if node.get("opcode").and_then(|o| o.as_str()) == Some("!") =>
        {
            let inner = node.get("inner")?.as_array()?;
            find_presence_guard(inner.first()?, !negated)
        }
        "CallExpr" | "CXXMemberCallExpr" | "CXXOperatorCallExpr" => {
            let cal = callee_name(node).unwrap_or_default();
            if cal == "has_arg" {
                if let Some(f) = call_field_literal(node) {
                    return Some((f, "has_arg".to_string(), negated));
                }
            }
            if cal == "empty" {
                // Real Clang shape: the receiver lives inside the
                // MemberExpr callee (inner[0]), wrapped in cast/
                // temporary layers, and the outermost call there is
                // arg(f). Unwrap that chain directly; a nested arg()
                // inside some other receiver call does not count.
                fn unwrap_receiver<'a>(mut cur: &'a Value) -> Option<&'a Value> {
                    loop {
                        match kind(cur) {
                            "CallExpr" | "CXXMemberCallExpr" | "CXXOperatorCallExpr" => return Some(cur),
                            "ImplicitCastExpr" | "MaterializeTemporaryExpr" | "CXXBindTemporaryExpr"
                            | "ParenExpr" | "ExprWithCleanups" | "MemberExpr" => {
                                let inners = cur.get("inner")?.as_array()?;
                                cur = inners.first()?;
                            }
                            _ => return None,
                        }
                    }
                }
                if let Some(inners) = node.get("inner").and_then(|i| i.as_array()) {
                    // Real dumps: receiver inside MemberExpr (inner[0]).
                    // Synthetic test shape: receiver as first argument.
                    let candidates: Vec<Option<&Value>> = inners
                        .iter()
                        .map(|child| unwrap_receiver(child))
                        .collect();
                    for cand in candidates.into_iter().flatten() {
                        if callee_name(cand).is_some_and(|c| c == "arg") {
                            if let Some(f) = call_field_literal(cand) {
                                return Some((f, "arg-empty-check".to_string(), negated));
                            }
                        }
                    }
                }
            }
            // Fall through: search children (nested guards).
            let inners = node.get("inner").and_then(|i| i.as_array())?;
            for child in inners {
                if let Some(found) = find_presence_guard(child, negated) {
                    return Some(found);
                }
            }
            None
        }
        _ => {
            let inners = node.get("inner").and_then(|i| i.as_array())?;
            for child in inners {
                if let Some(found) = find_presence_guard(child, negated) {
                    return Some(found);
                }
            }
            None
        }
    }
}

/// Inter-field dependencies: IfStmt conditions testing presence of
/// one arg (has_arg / arg(...).empty()) guarding reads of others.
fn collect_dependencies(
    v: &Value,
    helpers: &HashMap<String, String>,
    consts: &BTreeMap<String, i64>,
    line_of: &dyn Fn(&Value) -> Option<u64>,
    out: &mut Vec<DependencyFact>,
) {
    match v {
        Value::Object(_) => {
            if kind(v) == "IfStmt" {
                let inner: Vec<&Value> = v
                    .get("inner")
                    .and_then(|i| i.as_array())
                    .map(|a| a.iter().collect())
                    .unwrap_or_default();
                if let Some(cond) = inner.first() {
                    // Condition polarity matters: a negated guard
                    // (`!has_arg(f)`, `!arg(f).empty()`) conditions the
                    // then-branch on absence, not presence.
                    let cond_field = find_presence_guard(cond, false).map(|(f, base, neg)| {
                        let then_kind = if neg {
                            format!("{base}-negated")
                        } else {
                            base
                        };
                        (f, then_kind)
                    });
                    if let Some((cfield, ckind)) = cond_field {
                        // then-branch = inner[1], else-branch = inner[2]
                        let branch_fields = |branch: &Value| -> Vec<String> {
                            let mut bnodes = Vec::new();
                            walk(branch, &mut bnodes);
                            let mut fields = BTreeSet::new();
                            for bn in bnodes {
                                if !matches!(kind(bn), "CallExpr" | "CXXMemberCallExpr") {
                                    continue;
                                }
                                let Some(cal) = callee_name(bn) else { continue };
                                let bargs = call_args(bn, consts);
                                let first_q = bargs.first().is_some_and(|a| a.contains("query"));
                                if (helpers.contains_key(&cal) && first_q) || cal == "arg" {
                                    if let Some(f) = call_field_literal(bn) {
                                        fields.insert(f);
                                    }
                                }
                            }
                            fields.into_iter().collect()
                        };
                        if let Some(then_b) = inner.get(1) {
                            let fields = branch_fields(then_b);
                            if !fields.is_empty() {
                                out.push(DependencyFact {
                                    condition_field: cfield.clone(),
                                    condition_kind: ckind.clone(),
                                    line: line_of(cond),
                                    conditioned_fields: fields,
                                });
                            }
                        }
                        if let Some(else_b) = inner.get(2) {
                            let fields = branch_fields(else_b);
                            if !fields.is_empty() {
                                out.push(DependencyFact {
                                    condition_field: cfield,
                                    condition_kind: format!("{ckind}-else"),
                                    line: line_of(cond),
                                    conditioned_fields: fields,
                                });
                            }
                        }
                    }
                }
            }
            if let Value::Object(m) = v {
                for x in m.values() {
                    collect_dependencies(x, helpers, consts, line_of, out);
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                collect_dependencies(x, helpers, consts, line_of, out);
            }
        }
        _ => {}
    }
}

struct HandlerFacts {
    /// False when the handler/delegate dump itself failed
    /// (empty facts are then indistinguishable from a
    /// genuinely empty body without this flag).
    dump_ok: bool,
    reads: Vec<Fact>,
    rejects: Vec<RejectFact>,
    delegates: Vec<String>,
    request_types: Vec<String>,
    response_serializers: Vec<String>,
    dependencies: Vec<DependencyFact>,
    callbacks: Vec<String>,
    callback_result_types: Vec<String>,
    answer_kinds: Vec<String>,
    primary_request_types: Vec<String>,
    primary_constructions: Vec<PrimaryConstruction>,
    dispatch_edges: Vec<DispatchEdge>,
    call_sigs: Vec<CallSig>,
    gate_fields: Vec<String>,
    converted_fields: Vec<String>,
    full_mode_serializers: Vec<String>,
}

fn handler_facts_from_objs(
    objs: &[Value],
    helpers: &HashMap<String, String>,
    consts: &BTreeMap<String, i64>,
    line_of: &dyn Fn(&Value) -> Option<u64>,
) -> HandlerFacts {
    handler_facts_from_objs_cm(objs, helpers, consts, line_of, &BTreeSet::new(), true)
}

fn handler_facts_from_objs_cm(
    objs: &[Value],
    helpers: &HashMap<String, String>,
    consts: &BTreeMap<String, i64>,
    line_of: &dyn Fn(&Value) -> Option<u64>,
    client_methods: &BTreeSet<String>,
    dump_ok: bool,
) -> HandlerFacts {
    let arr = Value::Array(objs.to_vec());
    let mut nodes = Vec::new();
    walk(&arr, &mut nodes);
    let mut arg_reads: Vec<Fact> = Vec::new();
    let mut rejects: Vec<RejectFact> = Vec::new();
    let mut delegates: BTreeSet<String> = BTreeSet::new();
    let mut seen = std::collections::HashSet::new();

    // td_api request types: return types of make_object calls
    // (`object_ptr<td_api::X>`) and direct td_api constructions.
    // Variable declarations are excluded (call/construct exprs only).
    let mut request_types: BTreeSet<String> = BTreeSet::new();
    let mut response_serializers: BTreeSet<String> = BTreeSet::new();
    const TD_INFRA_JSON: &[&str] = &[
        "JsonObject", "JsonValue", "JsonBool", "JsonTrue", "JsonString", "JsonArray",
        "JsonNumber", "JsonNull", "Jsonable", "JsonValueScope", "JsonObjectScope",
    ];
    for n in &nodes {
        if !matches!(kind(n), "CXXConstructExpr" | "CXXTemporaryObjectExpr" | "CallExpr" | "CXXMemberCallExpr" | "CXXOperatorCallExpr") {
            continue;
        }
        let qt = n
            .get("type")
            .and_then(|t| t.get("qualType"))
            .and_then(|q| q.as_str())
            .unwrap_or("");
        // make_object<td_api::X> return types look like
        // `object_ptr<td::td_api::X>`; extract X from call-like
        // nodes only (construction expressions included).
        if qt.contains("object_ptr<") {
            for name in td_api_type_names(qt) {
                if name != "Function" && name != "Object" && name != "object_ptr" {
                    request_types.insert(name);
                }
            }
        }
        if matches!(kind(n), "CXXConstructExpr" | "CXXTemporaryObjectExpr") {
            // Json* response serializer constructions.
            let mut idx = 0;
            let bytes = qt.as_bytes();
            while idx + 4 <= bytes.len() {
                if &qt[idx..idx + 4] == "Json" {
                    let rest = &qt[idx + 4..];
                    let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    let full = format!("Json{name}");
                    if !name.is_empty()
                        && name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                        && !TD_INFRA_JSON.contains(&full.as_str())
                    {
                        response_serializers.insert(full);
                    }
                    idx += 4 + name.len();
                } else {
                    idx += 1;
                }
            }
        }
    }

    // var -> documented field bindings (shared by primary
    // construction tracing and gate-field harvesting).
        // var -> documented field, from `auto x = query->arg("f")`
        // initializers and later `x = query->arg("f")` assignments
        // (predeclared variables assigned after declaration).
        let mut var_field: HashMap<String, String> = HashMap::new();
        // Bounded root-chain literal search: follow only cast/
        // materialize wrappers and single-arg wrapper calls
        // (trim/to_lower/.str()/move_as_ok_unsafe) from the root;
        // composite initializers (make_object<...> aggregating
        // several fields) bind NOTHING - their sub-args belong to
        // sub-objects, not to the variable being bound.
        let arg_literal_inner = |node: &Value| -> Option<String> {
            fn unwrap_shallow<'a>(mut v: &'a Value) -> &'a Value {
                loop {
                    match kind(v) {
                        "ImplicitCastExpr" | "MaterializeTemporaryExpr" | "CXXBindTemporaryExpr" | "ExprWithCleanups" => {
                            match v.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                                Some(inner) => v = inner,
                                None => return v,
                            }
                        }
                        "CXXConstructExpr" => {
                            match v.get("inner").and_then(|i| i.as_array()) {
                                Some(a) if a.len() == 1 => v = &a[0],
                                Some(a) if a.len() == 2 => v = &a[1],
                                _ => return v,
                            }
                        }
                        _ => return v,
                    }
                }
            }
            let mut cur = unwrap_shallow(node);
            // VarDecl entry: descend into the initializer root.
            if kind(cur) == "VarDecl" {
                match cur.get("inner").and_then(|i| i.as_array()).and_then(|a| a.last()) {
                    Some(init) => cur = unwrap_shallow(init),
                    None => return None,
                }
            }
            for _ in 0..5 {
                if !matches!(kind(cur), "CallExpr" | "CXXMemberCallExpr") {
                    // Non-call root (e.g. TRY_RESULT temp holding a
                    // Result construction): bounded deep search.
                    let mut sub = Vec::new();
                    walk(cur, &mut sub);
                    let has_make_object = sub.iter().any(|x| callee_name(x).as_deref() == Some("make_object"));
                    if !has_make_object {
                        for x in &sub {
                            let cn2 = callee_name(x);
                            match cn2.as_deref() {
                                Some("get_user_id") | Some("get_chat_id") => {
                                    // Literal wins over convention.
                                    let mut asub = Vec::new();
                                    walk(x, &mut asub);
                                    if let Some(lit) = asub.iter().find(|y| kind(y) == "StringLiteral").and_then(|y| str_lit(y)) {
                                        return Some(lit);
                                    }
                                    return Some(if cn2.as_deref() == Some("get_user_id") { "user_id".to_string() } else { "chat_id".to_string() });
                                }
                                _ => {}
                            }
                            let is_arg_like = match cn2.as_deref() {
                                Some("arg") => true,
                                Some(c) => c.starts_with("get_") && c.ends_with("_arg"),
                                None => false,
                            };
                            if is_arg_like {
                                let mut asub = Vec::new();
                                walk(x, &mut asub);
                                if let Some(lit) = asub.iter().find(|y| kind(y) == "StringLiteral").and_then(|y| str_lit(y)) {
                                    return Some(lit);
                                }
                            }
                        }
                    }
                    return None;
                }
                let Some(cn) = callee_name(cur) else { return None };
                if cn == "get_user_id" || cn == "get_chat_id" {
                    // Explicit field literal wins over the
                    // zero-literal default convention
                    // (get_user_id(query, "chat_id") reads chat_id).
                    let inner: Vec<&Value> = cur.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                    for a in inner.iter().skip(1) {
                        let mut asub = Vec::new();
                        walk(a, &mut asub);
                        if let Some(lit) = asub.iter().find(|y| kind(y) == "StringLiteral").and_then(|y| str_lit(y)) {
                            return Some(lit);
                        }
                    }
                    return Some(if cn == "get_user_id" { "user_id".to_string() } else { "chat_id".to_string() });
                }
                let is_arg_like = cn == "arg" || (cn.starts_with("get_") && cn.ends_with("_arg"));
                if is_arg_like {
                    let inner: Vec<&Value> = cur.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                    for a in inner.iter().skip(1) {
                        let mut asub = Vec::new();
                        walk(a, &mut asub);
                        if let Some(lit) = asub.iter().find(|y| kind(y) == "StringLiteral").and_then(|y| str_lit(y)) {
                            return Some(lit);
                        }
                    }
                    return None;
                }
                if cn == "str" || cn == "move_as_ok_unsafe" {
                    // Object expression is inside inner[0] (callee);
                    // synthetic/fallback shapes may carry it as an
                    // explicit argument instead - search both.
                    let inner: Vec<&Value> = cur.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                    let mut next: Option<&Value> = None;
                    for part in &inner {
                        let mut osub = Vec::new();
                        walk(part, &mut osub);
                        for x in &osub {
                            if matches!(kind(x), "CallExpr" | "CXXMemberCallExpr") {
                                if let Some(c2) = callee_name(x) {
                                    if c2 == "arg" || (c2.starts_with("get_") && c2.ends_with("_arg")) || c2 == "get_user_id" || c2 == "get_chat_id" {
                                        next = Some(x);
                                        break;
                                    }
                                }
                            }
                        }
                        if next.is_some() {
                            break;
                        }
                    }
                    match next {
                        Some(n) => {
                            cur = n;
                            continue;
                        }
                        None => return None,
                    }
                }
                // Single-explicit-arg wrapper call: descend into it.
                let inner: Vec<&Value> = cur.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                if inner.len() == 2 {
                    cur = unwrap_shallow(inner[1]);
                    continue;
                }
                // Fallback: bounded subtree search for an arg-like
                // call, ONLY when the root subtree contains no
                // make_object construction (composite initializers
                // aggregating several fields must not bind).
                let mut sub = Vec::new();
                walk(cur, &mut sub);
                let has_make_object = sub.iter().any(|x| callee_name(x).as_deref() == Some("make_object"));
                if !has_make_object {
                    for x in &sub {
                        let cn2 = callee_name(x);
                        match cn2.as_deref() {
                            Some("get_user_id") | Some("get_chat_id") => {
                                let mut asub = Vec::new();
                                walk(x, &mut asub);
                                if let Some(lit) = asub.iter().find(|y| kind(y) == "StringLiteral").and_then(|y| str_lit(y)) {
                                    return Some(lit);
                                }
                                return Some(if cn2.as_deref() == Some("get_user_id") { "user_id".to_string() } else { "chat_id".to_string() });
                            }
                            _ => {}
                        }
                        let is_arg_like = match cn2.as_deref() {
                            Some("arg") => true,
                            Some(c) => c.starts_with("get_") && c.ends_with("_arg"),
                            None => false,
                        };
                        if is_arg_like {
                            let mut asub = Vec::new();
                            walk(x, &mut asub);
                            if let Some(lit) = asub.iter().find(|y| kind(y) == "StringLiteral").and_then(|y| str_lit(y)) {
                                return Some(lit);
                            }
                        }
                    }
                }
                return None;
            }
            None
        };
        // Choke point: an empty string literal (arg("")) is
        // NEVER a field-name binding. Some("") is reserved
        // for the ProvenIndependent sentinel in trace results;
        // letting arg_literal mint it would make unresolved
        // origins indistinguishable from proven-independent
        // ones (review A probes: .str()/inline/to_double paths).
        let arg_literal = |node: &Value| -> Option<String> {
            arg_literal_inner(node).filter(|x| !x.is_empty())
        };
        let mut converter_bound: BTreeSet<String> = BTreeSet::new();
        for n in &nodes {
            if kind(n) == "VarDecl" {
                if let Some(vname) = n.get("name").and_then(|v| v.as_str()) {
                    if let Some(lit) = arg_literal(n) {
                        var_field.insert(vname.to_string(), lit);
                    }
                }
            } else if kind(n) == "BinaryOperator"
                && n.get("opcode").and_then(|v| v.as_str()) == Some("=")
            {
                let inner: Vec<&Value> = n.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                if let (Some(lhs), Some(rhs)) = (inner.first(), inner.get(1)) {
                    let mut lsub = Vec::new();
                    walk(lhs, &mut lsub);
                    if let Some(vname) = lsub.iter().find(|x| kind(x) == "DeclRefExpr").and_then(|x| decl_ref_name(x)) {
                        if let Some(lit) = arg_literal(rhs) {
                            var_field.insert(vname, lit);
                        }
                    }
                }
            } else if kind(n) == "CXXOperatorCallExpr" {
                // td::string assignment: operator=(lhs, rhs) with
                // implicit callee at inner[0], object at inner[1].
                let inner: Vec<&Value> = n.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                let is_assign = inner.first().is_some_and(|cal| {
                    let mut csub = Vec::new();
                    walk(cal, &mut csub);
                    csub.iter().any(|x| kind(x) == "DeclRefExpr" && decl_ref_name(x).as_deref() == Some("operator="))
                });
                if is_assign {
                    if let (Some(lhs), Some(rhs)) = (inner.get(1), inner.get(2)) {
                        let mut lsub = Vec::new();
                        walk(lhs, &mut lsub);
                        if let Some(vname) = lsub.iter().find(|x| kind(x) == "DeclRefExpr").and_then(|x| decl_ref_name(x)) {
                            if let Some(lit) = arg_literal(rhs) {
                                var_field.insert(vname, lit);
                            }
                        }
                    }
                }
            }
        }
        // Propagate bindings through copy chains (TRY_RESULT temps:
        // r_user_id = get_user_id(...); user_id = r_user_id.move_as_ok_unsafe()).
        for _round in 0..3 {
            let mut added = false;
            for n in &nodes {
                let (target_var, rhs): (Option<String>, Option<&Value>) = if kind(n) == "VarDecl" {
                    (n.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()), n.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()))
                } else if kind(n) == "BinaryOperator" && n.get("opcode").and_then(|v| v.as_str()) == Some("=") {
                    let inner: Vec<&Value> = n.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                    let lhs_name = inner.first().and_then(|lhs| {
                        let mut lsub = Vec::new();
                        walk(lhs, &mut lsub);
                        lsub.iter().find(|x| kind(x) == "DeclRefExpr").and_then(|x| decl_ref_name(x))
                    });
                    (lhs_name, inner.get(1).copied())
                } else {
                    (None, None)
                };
                if let (Some(vname), Some(rhs)) = (target_var, rhs) {
                    if !var_field.contains_key(&vname) {
                        // Only copy-shaped RHS propagate bindings
                        // (bare variable or move_as_ok_unsafe() on a
                        // bound temp). Composite initializers
                        // (make_object<...> aggregating several
                        // fields) must NOT bind the aggregate var to
                        // a sub-field.
                        fn unwrap_copy<'a>(mut v: &'a Value) -> &'a Value {
                            loop {
                                match kind(v) {
                                    "ImplicitCastExpr" | "MaterializeTemporaryExpr" | "CXXBindTemporaryExpr" | "ExprWithCleanups" => {
                                        match v.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                                            Some(inner) => v = inner,
                                            None => return v,
                                        }
                                    }
                                    "CXXConstructExpr" => {
                                        match v.get("inner").and_then(|i| i.as_array()) {
                                            Some(a) if a.len() == 1 => v = &a[0],
                                            Some(a) if a.len() == 2 => v = &a[1],
                                            _ => return v,
                                        }
                                    }
                                    _ => return v,
                                }
                            }
                        }
                        let root = unwrap_copy(rhs);
                        let is_copy_shape = kind(root) == "DeclRefExpr"
                            || (matches!(kind(root), "CallExpr" | "CXXMemberCallExpr")
                                && callee_name(root).as_deref() == Some("move_as_ok_unsafe"));
                        if is_copy_shape {
                            let mut sub = Vec::new();
                            walk(rhs, &mut sub);
                            if let Some(f) = sub.iter().find_map(|x| {
                                if kind(x) == "DeclRefExpr" {
                                    decl_ref_name(x).and_then(|r| var_field.get(&r).cloned())
                                } else {
                                    None
                                }
                            }) {
                                var_field.insert(vname, f);
                                added = true;
                            }
                        }
                    }
                }
            }
            if !added {
                break;
            }
        }

    // Converter fallback bindings for vars still unbound after
    // literal+propagation passes: TRY_RESULT(photo,
    // get_input_chat_photo(...)) / result=get_inline_query_result
    // - varname (temp-normalized) is the documented field.
    for n in &nodes {
        if kind(n) == "VarDecl" {
            if let Some(vname) = n.get("name").and_then(|v| v.as_str()) {
                if !var_field.contains_key(vname) {
                    let stem = vname
                        .strip_prefix("r_")
                        .unwrap_or(vname)
                        .trim_end_matches(|c: char| c.is_ascii_digit());
                    let mut sub = Vec::new();
                    walk(n, &mut sub);
                    let converter_hit = !stem.is_empty() && sub.iter().any(|x| {
                        callee_name(x).is_some_and(|c| c.starts_with("get_") && c.contains(stem))
                    });
                    if converter_hit {
                        let field = stem.to_string();
                        var_field.insert(vname.to_string(), field.clone());
                        converter_bound.insert(field);
                    }
                }
            }
        }
    }

        // Propagate bindings through copy chains (TRY_RESULT temps:
        // r_user_id = get_user_id(...); user_id = r_user_id.move_as_ok_unsafe()).
        for _round in 0..3 {
            let mut added = false;
            for n in &nodes {
                let (target_var, rhs): (Option<String>, Option<&Value>) = if kind(n) == "VarDecl" {
                    (n.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()), n.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()))
                } else if kind(n) == "BinaryOperator" && n.get("opcode").and_then(|v| v.as_str()) == Some("=") {
                    let inner: Vec<&Value> = n.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                    let lhs_name = inner.first().and_then(|lhs| {
                        let mut lsub = Vec::new();
                        walk(lhs, &mut lsub);
                        lsub.iter().find(|x| kind(x) == "DeclRefExpr").and_then(|x| decl_ref_name(x))
                    });
                    (lhs_name, inner.get(1).copied())
                } else {
                    (None, None)
                };
                if let (Some(vname), Some(rhs)) = (target_var, rhs) {
                    if !var_field.contains_key(&vname) {
                        // Only copy-shaped RHS propagate bindings
                        // (bare variable or move_as_ok_unsafe() on a
                        // bound temp). Composite initializers
                        // (make_object<...> aggregating several
                        // fields) must NOT bind the aggregate var to
                        // a sub-field.
                        fn unwrap_copy<'a>(mut v: &'a Value) -> &'a Value {
                            loop {
                                match kind(v) {
                                    "ImplicitCastExpr" | "MaterializeTemporaryExpr" | "CXXBindTemporaryExpr" | "ExprWithCleanups" => {
                                        match v.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                                            Some(inner) => v = inner,
                                            None => return v,
                                        }
                                    }
                                    "CXXConstructExpr" => {
                                        match v.get("inner").and_then(|i| i.as_array()) {
                                            Some(a) if a.len() == 1 => v = &a[0],
                                            Some(a) if a.len() == 2 => v = &a[1],
                                            _ => return v,
                                        }
                                    }
                                    _ => return v,
                                }
                            }
                        }
                        let root = unwrap_copy(rhs);
                        let is_copy_shape = kind(root) == "DeclRefExpr"
                            || (matches!(kind(root), "CallExpr" | "CXXMemberCallExpr")
                                && callee_name(root).as_deref() == Some("move_as_ok_unsafe"));
                        if is_copy_shape {
                            let mut sub = Vec::new();
                            walk(rhs, &mut sub);
                            if let Some(f) = sub.iter().find_map(|x| {
                                if kind(x) == "DeclRefExpr" {
                                    decl_ref_name(x).and_then(|r| var_field.get(&r).cloned())
                                } else {
                                    None
                                }
                            }) {
                                var_field.insert(vname, f);
                                added = true;
                            }
                        }
                    }
                }
            }
            if !added {
                break;
            }
        }


    // Primary TL request types: make_object<td_api::X> passed as
    // the first argument of send_request/do_send_request/
    // do_send_message - the construction actually dispatched to
    // TDLib (breaks overlap ties among referenced types).
    let mut primary_request_types: BTreeSet<String> = BTreeSet::new();
    let mut dispatch_edges: Vec<DispatchEdge> = Vec::new();
    let mut primary_constructions: Vec<PrimaryConstruction> = Vec::new();
    // Trace ONLY an arg's root expression (through cast/materialize
    // wrappers): a variable, or an inline arg()/get_*_arg() call.
    // Composite subtrees (nested make_object payloads, delegate
    // calls) trace to None - their first variable is a
    // sub-component, not the positional field identity.
    /// Dump-local member assignment census (S1.4).
    /// `stores`: unconditional `this`-receiver assignments by
    /// member name (traced origins). `poisoned`: member names
    /// with any non-proving store form in the dump (other
    /// receiver, compound assignment, conditional branch,
    /// non-`operator=` operator call) - reads stay Unknown.
    struct MemberCensus {
        /// (dump pre-order index, traced origin) per member.
        stores: HashMap<String, Vec<(usize, Option<String>)>>,
        /// Dump pre-order indices of poisoning stores.
        poisoned: HashMap<String, Vec<usize>>,
    }

    fn member_census_lookup(
        stores: &HashMap<String, Vec<(usize, Option<String>)>>,
        poisoned: &HashMap<String, Vec<usize>>,
        member: &str,
        read_order: usize,
    ) -> Option<String> {
        // Only stores preceding the read in dump order can
        // prove its value; any poison before the read blocks.
        if poisoned
            .get(member)
            .map(|os| os.iter().any(|&o| o < read_order))
            .unwrap_or(false)
        {
            return None;
        }
        // Assignment-aware ValueOrigin for member reads: proven
        // only when the dump contains at least one store to this
        // member and every store is proven-independent (literal)
        // or unanimously forwarded from one documented arg.
        // No store in dump -> Unknown (stores may live in other
        // translation units); mixed/unknown stores -> Unknown.
        let all_stores = stores.get(member)?;
        let stores: Vec<&Option<String>> = all_stores
            .iter()
            .filter(|(ord, _)| *ord < read_order)
            .map(|(_, origin)| origin)
            .collect();
        if stores.is_empty() {
            return None;
        }
        if stores.iter().all(|o| o.as_deref() == Some("")) {
            return Some(String::new());
        }
        // Mixed provenance (some stores literal-independent,
        // others forwarded) is ambiguous: the member's value
        // depends on which store ran last.
        let mut names: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        let mut has_literal = false;
        for o in stores {
            match o.as_deref() {
                Some("") => {
                    has_literal = true;
                }
                Some(n) => {
                    names.insert(n);
                }
                None => return None,
            }
        }
        if has_literal && !names.is_empty() {
            return None;
        }
        if names.len() == 1 {
            return Some(names.into_iter().next().unwrap().to_string());
        }
        None
    }

    fn trace_arg_rec(
        arg: &Value,
        var_field: &HashMap<String, String>,
        arg_literal: &dyn Fn(&Value) -> Option<String>,
        member_census: &MemberCensus,
        read_order: usize,
    ) -> Option<String> {
        fn unwrap<'a>(mut v: &'a Value) -> &'a Value {
            loop {
                match kind(v) {
                    "ImplicitCastExpr" | "MaterializeTemporaryExpr" | "CXXBindTemporaryExpr" | "ExprWithCleanups" => {
                        match v.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                            Some(inner) => v = inner,
                            None => return v,
                        }
                    }
                    // Single-value-arg constructions (td::Slice from
                    // MutableSlice etc.) wrap the traced variable:
                    // dumps carry only the value arg (len 1) or
                    // ctor+value (len 2).
                    "CXXConstructExpr" => {
                        match v.get("inner").and_then(|i| i.as_array()) {
                            Some(a) if a.len() == 1 => v = &a[0],
                            Some(a) if a.len() == 2 => v = &a[1],
                            _ => return v,
                        }
                    }
                    _ => return v,
                }
            }
        }
        let root = unwrap(arg);
        // ValueOrigin encoding in the returned Option<String>:
        //   Some(doc_arg)  - traced to a documented argument
        //   Some("")       - ProvenIndependent (literal value
        //                    only; member reads stay Unknown)
        //   None           - Unknown (unresolved provenance)
        // Unknown must never be read as ProvenIndependent.
        if matches!(kind(root), "IntegerLiteral" | "StringLiteral" | "CharacterLiteral" | "FloatingLiteral" | "CXXBoolLiteralExpr") {
            return Some(String::new());
        }
        // Gate-resolved chat object member: chat_info->supergroup_id
        // where the handler bound chat_id from arg("chat_id") and
        // resolved it through check_chat before get_chat(chat_id).
        if kind(root) == "MemberExpr" {
            let member_name = root
                .get("name")
                .and_then(|v| v.as_str())
                .or_else(|| root.get("member").and_then(|m| m.get("name")).and_then(|v| v.as_str()))
                .unwrap_or("");
            if member_name == "supergroup_id" && var_field.values().any(|f| f == "chat_id") {
                return Some("chat_id".to_string());
            }
            // Gate-resolved business connection object:
            // business_connection->id_ inside check_business_connection
            // lambdas is the documented business_connection_id.
            if member_name == "id_" {
                let mut osub = Vec::new();
                if let Some(obj) = root.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                    walk(obj, &mut osub);
                }
                let obj_is_business_connection = osub.iter().any(|x| {
                    kind(x) == "DeclRefExpr" && decl_ref_name(x).as_deref() == Some("business_connection")
                });
                if obj_is_business_connection {
                    return Some("business_connection_id".to_string());
                }
            }
            // Member reads are Unknown origin by default:
            // members can be assigned from query args in the
            // same handler (webhook_url_ = query->arg("url")),
            // so member access alone proves nothing about
            // independence. Dump-local assignment census
            // (member_stores) can prove or forward a member
            // only when every in-dump store agrees.
            // Only direct `this`-receiver reads resolve through
            // the census (strict node after cast unwrapping -
            // nested receivers like this->sub_.x_ are not this
            // members); other-object reads stay Unknown.
            let recv_is_this = root
                .get("inner")
                .and_then(|i| i.as_array())
                .and_then(|a| a.first())
                .map(|obj| {
                    let mut cur = obj;
                    loop {
                        match kind(cur) {
                            "ImplicitCastExpr" | "MaterializeTemporaryExpr" | "ExprWithCleanups" => {
                                match cur.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                                    Some(inner) => cur = inner,
                                    None => break,
                                }
                            }
                            _ => break,
                        }
                    }
                    kind(cur) == "CXXThisExpr"
                })
                .unwrap_or(false);
            if !recv_is_this {
                return None;
            }
            return member_census_lookup(&member_census.stores, &member_census.poisoned, member_name, read_order);
        }
        if kind(root) == "DeclRefExpr" {
            if let Some(rname) = decl_ref_name(root) {
                if let Some(f) = var_field.get(&rname) {
                    // "" in var_field is an empty string literal
                    // binding (arg("")), NOT ProvenIndependent:
                    // the sentinel collision must stay Unknown.
                    if f.is_empty() {
                        return None;
                    }
                    return Some(f.clone());
                }
                // Delegate parameter named after its documented
                // field (business_connection_id param of
                // check_business_connection): param identity is
                // the field identity in delegate dumps.
                let is_param = root
                    .get("referencedDecl")
                    .and_then(|r| r.get("kind"))
                    .and_then(|k| k.as_str())
                    == Some("ParmVarDecl");
                if is_param && rname.ends_with("_id") {
                    return Some(rname);
                }
                // FieldDecl reads resolve through the same member
                // census (implicit-this member access).
                let is_field = root
                    .get("referencedDecl")
                    .and_then(|r| r.get("kind"))
                    .and_then(|k| k.as_str())
                    == Some("FieldDecl");
                if is_field {
                    return member_census_lookup(&member_census.stores, &member_census.poisoned, &rname, read_order);
                }
            }
            return None;
        }
        if matches!(kind(root), "CallExpr" | "CXXMemberCallExpr") {
            // Numeric conversion wrappers (to_double(var),
            // to_integer(arg(...))) preserve the argument's field
            // identity through recursion (Query-overload location
            // construction: to_double(latitude_var)).
            if let Some(cn) = callee_name(root) {
                if cn.contains("to_double") || cn.contains("to_integer") || cn == "move" {
                    if let Some(inner_arg) = root.get("inner").and_then(|i| i.as_array()).and_then(|a| a.get(1)) {
                        return trace_arg_rec(inner_arg, var_field, arg_literal, member_census, read_order);
                    }
                }
                // Member .str() on a bound var: trace the object var.
                if cn == "str" {
                    if let Some(obj) = root.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                        let mut sub = Vec::new();
                        walk(obj, &mut sub);
                        for x in &sub {
                            if kind(x) == "DeclRefExpr" {
                                if let Some(rname) = decl_ref_name(x) {
                                    if let Some(f) = var_field.get(&rname) {
                                        if !f.is_empty() {
                                            return Some(f.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            return arg_literal(root);
        }
        None
    }
    // Member-store census (S1.4): assignments to member fields
    // in this dump, classified by receiver (only implicit/explicit
    // `this` counts), conditionality (stores under if/loops/
    // conditional expressions poison the member), and store form
    // (plain `=`/ctor-init record; compound assignments,
    // non-assignment operator calls and other-receiver stores
    // poison). RHS origins traced through var_field/arg_literal
    // only (member reads inside RHS stay Unknown - conservative).
    // Dump pre-order index per node pointer (from the same
    // walk() traversal used everywhere): strict store-before-
    // read ordering for census lookups.
    // `nodes` was walked from the cloned `arr` tree above;
    // pointers in constructions point into that same clone.
    let order_map: HashMap<*const Value, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (*n as *const Value, i))
        .collect();
    let member_census: MemberCensus = {
        let mut stores: HashMap<String, Vec<(usize, Option<String>)>> = HashMap::new();
        let mut poisoned: HashMap<String, Vec<usize>> = HashMap::new();
        let empty_census = MemberCensus {
            stores: HashMap::new(),
            poisoned: HashMap::new(),
        };
        // Classify an LHS: Some((member_name, is_strict_this)).
        fn lhs_class(lhs: &Value) -> Option<(String, bool)> {
            let mut cur = lhs;
            loop {
                match kind(cur) {
                    "ImplicitCastExpr" | "MaterializeTemporaryExpr" | "CXXBindTemporaryExpr" | "ExprWithCleanups" => {
                        match cur.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                            Some(inner) => cur = inner,
                            None => return None,
                        }
                    }
                    "MemberExpr" => {
                        let n = cur
                            .get("name")
                            .and_then(|v| v.as_str())
                            .or_else(|| {
                                cur.get("member")
                                    .and_then(|m| m.get("name"))
                                    .and_then(|v| v.as_str())
                            })
                            .unwrap_or("");
                        if n.is_empty() {
                            return None;
                        }
                        // Strict receiver: after cast unwrapping the
                        // receiver node itself must be CXXThisExpr
                        // (nested paths like this->sub_.x_ are not
                        // direct this members).
                        let is_this = cur
                            .get("inner")
                            .and_then(|i| i.as_array())
                            .and_then(|a| a.first())
                            .map(|obj| {
                                let mut c = obj;
                                loop {
                                    match kind(c) {
                                        "ImplicitCastExpr" | "MaterializeTemporaryExpr" | "ExprWithCleanups" => {
                                            match c.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                                                Some(inner) => c = inner,
                                                None => break,
                                            }
                                        }
                                        _ => break,
                                    }
                                }
                                kind(c) == "CXXThisExpr"
                            })
                            .unwrap_or(false);
                        return Some((n.to_string(), is_this));
                    }
                    "DeclRefExpr" => {
                        let is_field = cur
                            .get("referencedDecl")
                            .and_then(|r| r.get("kind"))
                            .and_then(|k| k.as_str())
                            == Some("FieldDecl");
                        if !is_field {
                            return None;
                        }
                        let n = decl_ref_name(cur)?;
                        return Some((n, true));
                    }
                    _ => return None,
                }
            }
        }
        #[allow(clippy::too_many_arguments)]
        fn record(
            stores: &mut HashMap<String, Vec<(usize, Option<String>)>>,
            poisoned: &mut HashMap<String, Vec<usize>>,
            lhs: &Value,
            rhs: &Value,
            conditional: bool,
            order: usize,
            var_field: &HashMap<String, String>,
            arg_literal: &dyn Fn(&Value) -> Option<String>,
            empty_census: &MemberCensus,
        ) {
            if let Some((name, is_this)) = lhs_class(lhs) {
                if conditional || !is_this {
                    poisoned.entry(name).or_default().push(order);
                } else {
                    stores
                        .entry(name)
                        .or_default()
                        .push((order, trace_arg_rec(rhs, var_field, arg_literal, empty_census, 0)));
                }
            }
        }
        #[allow(clippy::too_many_arguments)]
        fn census_walk(
            v: &Value,
            conditional: bool,
            order_map: &HashMap<*const Value, usize>,
            stores: &mut HashMap<String, Vec<(usize, Option<String>)>>,
            poisoned: &mut HashMap<String, Vec<usize>>,
            var_field: &HashMap<String, String>,
            arg_literal: &dyn Fn(&Value) -> Option<String>,
            empty_census: &MemberCensus,
        ) {
            match v {
                Value::Object(_) => {
                    let k = kind(v);
                    let inner: Vec<&Value> = v
                        .get("inner")
                        .and_then(|i| i.as_array())
                        .map(|a| a.iter().collect())
                        .unwrap_or_default();
                    let my_order = order_map.get(&(v as *const Value)).copied().unwrap_or(usize::MAX);
                    match k {
                        "BinaryOperator" => {
                            let op = v.get("opcode").and_then(|o| o.as_str()).unwrap_or("");
                            if op == "=" {
                                if let (Some(lhs), Some(rhs)) = (inner.first(), inner.last()) {
                                    record(stores, poisoned, lhs, rhs, conditional, my_order, var_field, arg_literal, empty_census);
                                }
                            } else if op.ends_with('=') {
                                if let Some(lhs) = inner.first() {
                                    if let Some((name, _)) = lhs_class(lhs) {
                                        poisoned.entry(name).or_default().push(my_order);
                                    }
                                }
                            }
                        }
                        "UnaryOperator" => {
                            let op = v.get("opcode").and_then(|o| o.as_str()).unwrap_or("");
                            if op == "++" || op == "--" {
                                if let Some(operand) = inner.first() {
                                    if let Some((name, _)) = lhs_class(operand) {
                                        poisoned.entry(name).or_default().push(my_order);
                                    }
                                }
                            }
                        }
                        "CXXOperatorCallExpr" => {
                            let is_assign = inner.first().is_some_and(|cal| {
                                let mut csub = Vec::new();
                                walk(cal, &mut csub);
                                csub.iter().any(|x| {
                                    kind(x) == "DeclRefExpr"
                                        && decl_ref_name(x).as_deref() == Some("operator=")
                                })
                            });
                            if is_assign {
                                if let (Some(lhs), Some(rhs)) = (inner.get(1), inner.get(2)) {
                                    record(stores, poisoned, lhs, rhs, conditional, my_order, var_field, arg_literal, empty_census);
                                }
                            } else if let Some(lhs) = inner.get(1) {
                                if let Some((name, _)) = lhs_class(lhs) {
                                    poisoned.entry(name).or_default().push(my_order);
                                }
                            }
                        }
                        "CXXCtorInitializer" => {
                            let name = v
                                .get("anyInit")
                                .and_then(|a| a.get("name"))
                                .and_then(|x| x.as_str())
                                .unwrap_or("");
                            if !name.is_empty() {
                                if conditional {
                                    poisoned.entry(name.to_string()).or_default().push(my_order);
                                } else if let Some(init) = inner.first() {
                                    stores
                                        .entry(name.to_string())
                                        .or_default()
                                        .push((my_order, trace_arg_rec(init, var_field, arg_literal, empty_census, 0)));
                                }
                            }
                        }
                        _ => {}
                    }
                    let child_conditional = |idx: usize, node: &Value| -> bool {
                        match kind(node) {
                            "IfStmt" | "ConditionalOperator" | "BinaryConditionalOperator"
                            | "WhileStmt" | "ForStmt" | "SwitchStmt" => idx >= 1,
                            "DoStmt" => idx == 0,
                            // Short-circuit RHS executes conditionally;
                            // overloaded operator&&/|| (CXXOperatorCallExpr)
                            // is NOT short-circuit and stays out.
                            "BinaryOperator" => {
                                idx >= 1
                                    && matches!(
                                        node.get("opcode").and_then(|o| o.as_str()),
                                        Some("&&") | Some("||")
                                    )
                            }
                            _ => false,
                        }
                    };
                    if let Value::Object(m) = v {
                        for (key, child) in m.iter() {
                            if key == "inner" {
                                if let Value::Array(a) = child {
                                    for (idx, item) in a.iter().enumerate() {
                                        census_walk(
                                            item,
                                            conditional || child_conditional(idx, v),
                                            order_map,
                                            stores,
                                            poisoned,
                                            var_field,
                                            arg_literal,
                                            empty_census,
                                        );
                                    }
                                } else {
                                    census_walk(child, conditional, order_map, stores, poisoned, var_field, arg_literal, empty_census);
                                }
                            } else {
                                census_walk(child, conditional, order_map, stores, poisoned, var_field, arg_literal, empty_census);
                            }
                        }
                    }
                }
                Value::Array(a) => {
                    for item in a {
                        census_walk(item, conditional, order_map, stores, poisoned, var_field, arg_literal, empty_census);
                    }
                }
                _ => {}
            }
        }
        census_walk(&arr, false, &order_map, &mut stores, &mut poisoned, &var_field, &arg_literal, &empty_census);
        MemberCensus { stores, poisoned }
    };
    let trace_arg = |arg: &Value| -> Option<String> {
        let ord = order_map.get(&(arg as *const Value)).copied().unwrap_or(0);
        trace_arg_rec(arg, &var_field, &arg_literal, &member_census, ord)
    };
    let make_object_ctor = |v: &Value| -> Option<String> {
        let qt = v
            .get("type")
            .and_then(|t| t.get("qualType"))
            .and_then(|q| q.as_str())?;
        td_api_type_names(qt)
            .into_iter()
            .find(|name| name != "Function" && name != "Object" && name != "object_ptr")
    };
    for n in &nodes {
        if !matches!(kind(n), "CallExpr" | "CXXMemberCallExpr") {
            continue;
        }
        let Some(callee) = callee_name(n) else { continue };
        if !matches!(callee.as_str(), "send_request" | "do_send_request" | "do_send_message") {
            continue;
        }
        let Some(first_arg) = n.get("inner").and_then(|i| i.as_array()).and_then(|a| a.get(1)) else { continue };
        // Only the OUTERMOST make_object is the dispatched request;
        // nested constructions (messageSenderChat arguments etc.)
        // are payloads, not primaries. Conditional branches may
        // yield several outermost candidates at the same depth.
        fn collect_outermost_make_object<'a>(v: &'a Value, depth: usize, best: &mut Option<usize>, out: &mut Vec<(&'a Value, String)>) {
            // Genuine make_object CALLS only: wrapper exprs
            // (MaterializeTemporary/CXXBind/ImplicitCast) also
            // yield callee_name=="make_object" via their subtree
            // and poison the depth comparison with Function-typed
            // conversion wrappers.
            let is_make = matches!(kind(v), "CallExpr" | "CXXMemberCallExpr")
                && callee_name(v).as_deref() == Some("make_object");
            if is_make {
                match best {
                    Some(b) if depth > *b => return,
                    Some(b) if depth == *b => {}
                    _ => {
                        *best = Some(depth);
                        out.clear();
                    }
                }
                let qt = v
                    .get("type")
                    .and_then(|t| t.get("qualType"))
                    .and_then(|q| q.as_str())
                    .unwrap_or("");
                if let Some(name) = td_api_type_names(qt)
                    .into_iter()
                    .find(|name| name != "Function" && name != "Object" && name != "object_ptr")
                {
                    out.push((v, name));
                }
                return;
            }
            match v {
                Value::Object(m) => {
                    for x in m.values() {
                        collect_outermost_make_object(x, depth + 1, best, out);
                    }
                }
                Value::Array(a) => {
                    for x in a {
                        collect_outermost_make_object(x, depth + 1, best, out);
                    }
                }
                _ => {}
            }
        }
        let mut best_depth: Option<usize> = None;
        let mut outermost: Vec<(&Value, String)> = Vec::new();
        collect_outermost_make_object(first_arg, 0, &mut best_depth, &mut outermost);
        // Dispatch edge: link the dispatched ctor to the
        // callback class constructed at the same call site
        // (second argument subtree carries TdOn*Callback type).
        let callback_class: String = n
            .get("inner")
            .and_then(|i| i.as_array())
            .and_then(|a| a.get(2))
            .map(|cb_arg| {
                // Unique-token rule: collect every TdOn*Callback
                // token in the subtree types; ambiguous subtrees
                // (decoys, ternaries with two callbacks) yield no
                // edge instead of a first-match misattribution.
                let mut sub = Vec::new();
                walk(cb_arg, &mut sub);
                let mut tokens: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
                for x in &sub {
                    if let Some(qt) = x.get("type").and_then(|t| t.get("qualType")).and_then(|q| q.as_str()) {
                        for tok in qt.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                            if tok.starts_with("TdOn") && tok.ends_with("Callback") {
                                tokens.insert(tok.to_string());
                            }
                        }
                    }
                }
                if tokens.len() == 1 {
                    tokens.into_iter().next().unwrap()
                } else {
                    String::new()
                }
            })
            .unwrap_or_default();
        for (node, name) in outermost {
            primary_request_types.insert(name.clone());
            if !callback_class.is_empty() {
                let line = line_of(node);
                if !dispatch_edges
                    .iter()
                    .any(|e| e.ctor == name && e.callback == callback_class && e.line == line)
                {
                    dispatch_edges.push(DispatchEdge {
                        ctor: name.clone(),
                        callback: callback_class.clone(),
                        line,
                        origin: String::new(),
                    });
                }
            }
        }
    }
    // General construction recording (depth-2/3 positional source):
    // every genuine make_object call, attributed to its containing
    // function definition and recorded with that definition's
    // parameter-type signature - overloads merged by name in
    // delegate dumps (get_location Query vs JsonObject) stay
    // separable. Deduped by (ctor, line, sig).
    {
        let mut seen: std::collections::HashSet<(String, Option<u64>, String)> = std::collections::HashSet::new();
        let mut fn_defs: Vec<&Value> = Vec::new();
        for n in &nodes {
            if kind(n) == "CXXMethodDecl"
                && n.get("inner")
                    .and_then(|i| i.as_array())
                    .is_some_and(|a| a.iter().any(|c| kind(c) == "CompoundStmt"))
            {
                fn_defs.push(n);
            }
        }
        if fn_defs.is_empty() {
            fn_defs = nodes.iter().copied().collect();
        }
        for fdef in &fn_defs {
            let sig: Vec<String> = fdef
                .get("inner")
                .and_then(|i| i.as_array())
                .map(|a| {
                    a.iter()
                        .filter(|c| kind(c) == "ParmVarDecl")
                        .map(|p| {
                            p.get("type")
                                .and_then(|t| t.get("qualType"))
                                .and_then(|q| q.as_str())
                                .map(normalize_type_sig)
                                .unwrap_or_default()
                        })
                        .collect()
                })
                .unwrap_or_default();
            let sig_key = sig.join(",");
            // Guard-aware traversal: constructions inside an
            // IfStmt then-branch record the cond's traced fields
            // as branch guards (live_period -> liveLocation).
            fn cond_fields(
                cond: &Value,
                var_field: &HashMap<String, String>,
                arg_literal: &dyn Fn(&Value) -> Option<String>,
            ) -> Vec<String> {
                let mut sub = Vec::new();
                walk(cond, &mut sub);
                let mut out: Vec<String> = Vec::new();
                for x in &sub {
                    if kind(x) == "DeclRefExpr" {
                        if let Some(rname) = decl_ref_name(x) {
                            if let Some(f) = var_field.get(&rname) {
                                if !f.is_empty() && !out.contains(f) {
                                    out.push(f.clone());
                                }
                            }
                        }
                    }
                    if matches!(kind(x), "CallExpr" | "CXXMemberCallExpr") {
                        if let Some(lit) = arg_literal(x) {
                            if !out.contains(&lit) {
                                out.push(lit);
                            }
                        }
                    }
                }
                out
            }
            fn visit_constructions(
                v: &Value,
                conds: &[String],
                sig: &[String],
                sig_key: &str,
                var_field: &HashMap<String, String>,
                arg_literal: &dyn Fn(&Value) -> Option<String>,
                trace_arg: &dyn Fn(&Value) -> Option<String>,
                make_object_ctor: &dyn Fn(&Value) -> Option<String>,
                line_of: &dyn Fn(&Value) -> Option<u64>,
                seen: &mut std::collections::HashSet<(String, Option<u64>, String)>,
                out: &mut Vec<PrimaryConstruction>,
            ) {
                if kind(v) == "IfStmt" {
                    let inner: Vec<&Value> = v.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                    if let (Some(cond), Some(then_b)) = (inner.first(), inner.get(1)) {
                        let mut then_conds: Vec<String> = conds.to_vec();
                        for f in cond_fields(cond, var_field, arg_literal) {
                            if !then_conds.contains(&f) {
                                then_conds.push(f);
                            }
                        }
                        visit_constructions(cond, conds, sig, sig_key, var_field, arg_literal, trace_arg, make_object_ctor, line_of, seen, out);
                        visit_constructions(then_b, &then_conds, sig, sig_key, var_field, arg_literal, trace_arg, make_object_ctor, line_of, seen, out);
                        if let Some(else_b) = inner.get(2) {
                            visit_constructions(else_b, conds, sig, sig_key, var_field, arg_literal, trace_arg, make_object_ctor, line_of, seen, out);
                        }
                        return;
                    }
                }
                if matches!(kind(v), "CallExpr" | "CXXMemberCallExpr")
                    && callee_name(v).as_deref() == Some("make_object")
                {
                    if let Some(ctor) = make_object_ctor(v) {
                        let line = line_of(v);
                        if seen.insert((ctor.clone(), line, sig_key.to_string())) {
                            let fields: Vec<Option<String>> = v
                                .get("inner")
                                .and_then(|i| i.as_array())
                                .map(|a| a.iter().skip(1).map(|arg| trace_arg(arg)).collect())
                                .unwrap_or_default();
                            out.push(PrimaryConstruction { ctor, line, sig: sig.to_vec(), direct: true, origin: String::new(), guards: conds.to_vec(), fields });
                        }
                    }
                }
                match v {
                    Value::Object(m) => {
                        for x in m.values() {
                            visit_constructions(x, conds, sig, sig_key, var_field, arg_literal, trace_arg, make_object_ctor, line_of, seen, out);
                        }
                    }
                    Value::Array(a) => {
                        for x in a {
                            visit_constructions(x, conds, sig, sig_key, var_field, arg_literal, trace_arg, make_object_ctor, line_of, seen, out);
                        }
                    }
                    _ => {}
                }
            }
            visit_constructions(fdef, &[], &sig, &sig_key, &var_field, &arg_literal, &trace_arg, &make_object_ctor, line_of, &mut seen, &mut primary_constructions);
        }
    }
    // Call-site signatures for overload matching: (callee,
    // normalized first-arg type, full normalized argument
    // typesig, per-arg families) for every call in this dump.
    let call_sigs: Vec<CallSig> = {
        let mut set: BTreeSet<(String, String, String, String)> = BTreeSet::new();
        for n in &nodes {
            if !matches!(kind(n), "CallExpr" | "CXXMemberCallExpr") {
                continue;
            }
            let Some(callee) = callee_name(n) else { continue };
            let arg_types: Vec<String> = n
                .get("inner")
                .and_then(|i| i.as_array())
                .map(|a| {
                    a.iter()
                        .skip(1)
                        .filter_map(|arg| arg.get("type"))
                        .filter_map(|t| t.get("qualType"))
                        .filter_map(|q| q.as_str())
                        .map(normalize_type_sig)
                        .collect()
                })
                .unwrap_or_default();
            let arg0_type = arg_types.first().cloned().unwrap_or_default();
            let typesig = arg_types.join("+");
            let families = arg_types.iter().map(|t| first_param_family(t)).collect::<Vec<_>>().join("+");
            set.insert((callee, arg0_type, typesig, families));
        }
        set.into_iter()
            .map(|(callee, arg0_type, typesig, families)| CallSig { callee, arg0_type, typesig, families })
            .collect()
    };

    for n in nodes.iter().copied() {
        if !matches!(kind(n), "CallExpr" | "CXXMemberCallExpr") {
            continue;
        }
        let Some(callee) = callee_name(n) else { continue };
        let args = call_args(n, consts);
        let line = line_of(n);
        // Precise Query-first test: unwrapping cast/cleanup
        // wrappers, the first argument is itself Query-typed
        // (Query*/PromisedQueryPtr variable or query.get()
        // result) or a member call on a Query-typed receiver
        // (query->arg(...) feeding to_bool/get_* helpers).
        // The old rendered-repr substring test false-
        // positived on variables merely mentioning "query"
        // (int64 callback_query_id made send_request
        // register as a delegate), and a subtree search
        // still false-positives when a request construction
        // merely references the query variable deeper.
        // Fallback to the substring test only when the
        // unwrapped node carries no type at all (synthetic
        // fixtures without qualTypes).
        let first_is_query = {
            fn unwrap_arg(a: &Value) -> &Value {
                if matches!(kind(a), "ImplicitCastExpr" | "CXXBindTemporaryExpr" | "MaterializeTemporaryExpr" | "ExprWithCleanups" | "ParenExpr") {
                    if let Some(inner0) = a.get("inner").and_then(|i| i.as_array()).and_then(|x| x.first()) {
                        return unwrap_arg(inner0);
                    }
                }
                // String/Slice conversion constructions wrap a
                // member-call result: get_sticker_type(
                // query->arg("sticker_type")) arrives as
                // Slice{MutableSlice{query->arg(...)}}.
                if matches!(kind(a), "CXXConstructExpr" | "CXXTemporaryObjectExpr") {
                    // Only string/Slice conversion constructions
                    // wrap a member-call result this way; object_ptr
                    // conversions (send_request(make_object<..>))
                    // must not descend into construction args.
                    let ctype = a
                        .get("type")
                        .and_then(|t| t.get("qualType"))
                        .and_then(|q| q.as_str())
                        .unwrap_or("");
                    if sig_has_token(ctype, "Slice")
                        || sig_has_token(ctype, "MutableSlice")
                        || sig_has_token(ctype, "CSlice")
                        || sig_has_token(ctype, "MutableCSlice")
                        || sig_has_token(ctype, "string")
                        || sig_has_token(ctype, "basic_string")
                    {
                        if let Some(first_arg) = a
                            .get("inner")
                            .and_then(|i| i.as_array())
                            .and_then(|x| x.iter().find(|c| kind(c) != "CXXConstructorDecl"))
                        {
                            return unwrap_arg(first_arg);
                        }
                    }
                }
                a
            }
            let arg0 = n
                .get("inner")
                .and_then(|i| i.as_array())
                .and_then(|a| a.get(1));
            match arg0 {
                Some(a0raw) => {
                    let a0 = unwrap_arg(a0raw);
                    let root_type = a0
                        .get("type")
                        .and_then(|t| t.get("qualType"))
                        .and_then(|q| q.as_str())
                        .unwrap_or("");
                    if is_query_type(&root_type) {
                        true
                    } else if kind(a0) == "CXXMemberCallExpr" {
                        // Receiver of the member call: DeclRef
                        // with Query qualType inside inner[0].
                        let mut sub = Vec::new();
                        if let Some(recv) = a0.get("inner").and_then(|i| i.as_array()).and_then(|x| x.first()) {
                            walk(recv, &mut sub);
                        }
                        let mut has_typed = false;
                        let mut any_query = false;
                        for x in &sub {
                            if kind(x) == "DeclRefExpr" {
                                if let Some(q) = x
                                    .get("type")
                                    .and_then(|t| t.get("qualType"))
                                    .and_then(|q| q.as_str())
                                {
                                    has_typed = true;
                                    if is_query_type(q) {
                                        any_query = true;
                                    }
                                }
                            }
                        }
                        if has_typed {
                            any_query
                        } else {
                            args.first().is_some_and(|a| a.contains("query"))
                        }
                    } else if !root_type.is_empty() {
                        false
                    } else {
                        args.first().is_some_and(|a| a.contains("query"))
                    }
                }
                None => args.first().is_some_and(|a| a.contains("query")),
            }
        };
        let resolved_helper = {
            let arity = args.len();
            // First-parameter family from the call's first arg type.
            let fam_src = n
                .get("inner")
                .and_then(|i| i.as_array())
                .and_then(|a| a.get(1))
                .and_then(|a| a.get("type"))
                .and_then(|t| t.get("qualType"))
                .and_then(|q| q.as_str())
                .unwrap_or("");
            let fam = first_param_family(fam_src);
            // Full normalized type signature from actual arg types
            // (ImplicitCastExpr qualTypes carry target types in real
            // Clang dumps); distinguishes same-arity+same-family
            // overloads differing in later parameters.
            let call_typesig: String = n
                .get("inner")
                .and_then(|i| i.as_array())
                .map(|a| {
                    a.iter()
                        .skip(1)
                        .filter_map(|x| x.get("type").and_then(|t| t.get("qualType")).and_then(|q| q.as_str()))
                        .map(normalize_type_sig)
                        .collect::<Vec<_>>()
                        .join("+")
                })
                .unwrap_or_default();
            let full_key = format!("{callee}/{arity}:{fam}:{call_typesig}");
            let sig_key = format!("{callee}/{arity}:{fam}");
            let arity_key = format!("{callee}/{arity}");
            if helpers.contains_key(&full_key) {
                full_key
            } else if helpers.contains_key(&sig_key) {
                sig_key
            } else if helpers.contains_key(&arity_key) {
                arity_key
            } else if helpers.keys().filter(|k| k.starts_with(&format!("{sig_key}:"))).count() == 1 {
                helpers.keys().find(|k| k.starts_with(&format!("{sig_key}:"))).unwrap().clone()
            } else {
                // Unique family variant for this arity (arg type
                // expressions often lack the parameter's exact type).
                let prefix = format!("{arity_key}:");
                let matches: Vec<&String> = helpers.keys().filter(|k| k.starts_with(&prefix)).collect();
                if matches.len() == 1 {
                    matches[0].clone()
                } else {
                    callee.clone()
                }
            }
        };
        // Variant fallback: same-arity+same-family overloads
        // (get_input_paid_media Query*+Slice vs Query*+JsonValue)
        // leave resolved_helper as the plain callee name, which
        // is not a helpers key. The callee still executes as a
        // helper: register it as a delegate (downstream merge
        // selects by first-param family; same-family overload
        // pairs still merge - harmless when the non-executed
        // overload's facts are empty) even when the read itself
        // cannot be attributed to one variant.
        let has_helper_variant = helpers.keys().any(|k| k.starts_with(&format!("{callee}/")));
        if has_helper_variant && first_is_query {
            delegates.insert(callee.clone());
        }
        if helpers.contains_key(&resolved_helper) && first_is_query {
            if let Some(field) = call_field_literal(n) {
                let key = format!("{resolved_helper}:{field}:{:?}", args);
                if seen.insert(key) {
                    arg_reads.push(Fact { field, helper: resolved_helper.clone(), args, line, via: String::new() });
                }
                // The helper body still executes: register it as
                // a delegate so downstream expansion merges its
                // nested reads (e.g. get_input_message_contents
                // -> get_input_media -> get_input_file).
                delegates.insert(callee.clone());
                continue;
            }
        }
        if callee == "arg" {
            if let Some(field) = call_field_literal(n) {
                let key = format!("direct:{field}");
                if seen.insert(key) {
                    arg_reads.push(Fact { field, helper: "direct-query-arg".into(), args, line, via: String::new() });
                }
            }
            continue;
        }
        // Multipart upload acceptance: Query::file(key) returns
        // the uploaded HttpFile for a form field (Query.h). This
        // is the precise evidence for the multipart property --
        // helper names merely containing "file" (e.g.
        // get_sticker_input_file, which only reads a file_id
        // string) are not upload evidence.
        if callee == "file" {
            let receiver_is_query = {
                let mut csub = Vec::new();
                if let Some(cal) = n.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                    walk(cal, &mut csub);
                }
                csub.iter().any(|x| {
                    kind(x) == "DeclRefExpr"
                        && x.get("type")
                            .and_then(|t| t.get("qualType"))
                            .and_then(|q| q.as_str())
                            .is_some_and(|q| is_query_type(q))
                })
            };
            if receiver_is_query {
                let field = call_field_literal(n).unwrap_or_else(|| "<dynamic>".to_string());
                let key = format!("queryfile:{field}");
                if seen.insert(key) {
                    arg_reads.push(Fact { field, helper: "query-file-arg".into(), args, line, via: String::new() });
                }
            }
            continue;
        }
        if callee.starts_with("do_") || callee.starts_with("process_") || (first_is_query && client_methods.contains(&callee)) {
            delegates.insert(callee.clone());
            continue;
        }
        if helpers.contains_key(&resolved_helper) {
            delegates.insert(callee.clone());
            continue;
        }
    }
    for n in nodes.iter() {
        if matches!(kind(n), "CallExpr" | "CXXMemberCallExpr" | "CXXConstructExpr") {
            if callee_name(n).is_some_and(|c| c.contains("Error")) {
                let mut sub = Vec::new();
                walk(n, &mut sub);
                let code = sub
                    .iter()
                    .find(|x| kind(x) == "IntegerLiteral")
                    .and_then(|x| x.get("value").and_then(|v| v.as_str()).map(|s| s.to_string()));
                let messages: Vec<String> = sub
                    .iter()
                    .filter(|x| kind(x) == "StringLiteral")
                    .filter_map(|x| str_lit(x))
                    .collect();
                rejects.push(RejectFact { line: line_of(n), error_code: code, messages });
            }
        }
    }
    // TdOn*Callback class names referenced in this function
    // (continuation classes that transform td_api results into
    // Json* answers - expanded in a later pass).
    let mut callbacks: BTreeSet<String> = BTreeSet::new();
    for n in &nodes {
        let texts: Vec<String> = [
            n.get("type").and_then(|t| t.get("qualType")).and_then(|q| q.as_str()).map(|x| x.to_string()),
            decl_ref_name(n),
        ]
        .into_iter()
        .flatten()
        .collect();
        for text in &texts {
            let mut search = 0;
            while let Some(pos) = text[search..].find("TdOn") {
                let abs = search + pos;
                let rest = &text[abs..];
                let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                if name.len() > 5 && name.ends_with("Callback") {
                    callbacks.insert(name.clone());
                }
                search = abs + 4;
            }
        }
    }
    // Field-scoped resolving-gate facts: variables bound from
    // query->arg("field") (VarDecl initializer or later assignment)
    // and passed to string-ID resolving gates
    // (check_chat/check_chat_no_fail/check_message/check_messages
    // take td::Slice at position 0 and resolve it inside), or the
    // arg() call inlined at the gate call site.
    let (gate_fields, converted_fields): (Vec<String>, Vec<String>) = {
        const GATE_DELEGATES: &[&str] = &["check_chat", "check_chat_no_fail", "check_message", "check_messages", "check_remote_file_id", "check_business_connection"];
        let mut fields_set: BTreeSet<String> = BTreeSet::new();
        for n in &nodes {
            if !matches!(kind(n), "CallExpr" | "CXXMemberCallExpr") {
                continue;
            }
            let Some(callee) = callee_name(n) else { continue };
            if !GATE_DELEGATES.contains(&callee.as_str()) {
                continue;
            }
            let Some(arg0) = n.get("inner").and_then(|i| i.as_array()).and_then(|a| a.get(1)) else { continue };
            let mut sub = Vec::new();
            walk(arg0, &mut sub);
            // Inline query->arg("field") at the call site.
            let mut found_field: Option<String> = None;
            for x in &sub {
                if callee_name(x).as_deref() == Some("arg") {
                    let mut asub = Vec::new();
                    walk(x, &mut asub);
                    if let Some(lit) = asub.iter().find(|y| kind(y) == "StringLiteral").and_then(|y| str_lit(y)).filter(|x| !x.is_empty()) {
                        found_field = Some(lit);
                        break;
                    }
                }
            }
            if found_field.is_none() {
                for x in &sub {
                    if kind(x) == "DeclRefExpr" {
                        if let Some(rname) = decl_ref_name(x) {
                            if let Some(f) = var_field.get(&rname) {
                                found_field = Some(f.clone());
                                break;
                            }
                        }
                    }
                }
            }
            if let Some(f) = found_field {
                if !f.is_empty() {
                    fields_set.insert(f);
                }
            }
        }
        // Inline numeric conversions: to_integer*(query->arg("f"))
        // or to_integer*(bound_var) - the documented string form is
        // parsed to the TL integer type at this site.
        let mut converted_set: BTreeSet<String> = fields_set.iter().cloned().collect();
        converted_set.extend(converter_bound.iter().cloned());
        for n in &nodes {
            if !matches!(kind(n), "CallExpr" | "CXXMemberCallExpr") {
                continue;
            }
            let Some(callee) = callee_name(n) else { continue };
            if !callee.contains("to_integer") {
                continue;
            }
            let Some(arg0) = n.get("inner").and_then(|i| i.as_array()).and_then(|a| a.get(1)) else { continue };
            if let Some(lit) = arg_literal(arg0) {
                converted_set.insert(lit);
                continue;
            }
            let mut sub = Vec::new();
            walk(arg0, &mut sub);
            for x in &sub {
                if kind(x) == "DeclRefExpr" {
                    if let Some(rname) = decl_ref_name(x) {
                        if let Some(f) = var_field.get(&rname) {
                            converted_set.insert(f.clone());
                        }
                    }
                }
            }
        }
        (fields_set.into_iter().collect::<Vec<String>>(), converted_set.into_iter().collect::<Vec<String>>())
    };

    // Full-mode serializer evidence: Json* constructions with a
    // literal true boolean argument (JsonChat(..., is_full=true)
    // in return_chat_full_info). Such serializers emit their
    // full-mode field union at this call site.
    let full_mode_serializers: Vec<String> = {
        let mut acc = BTreeSet::new();
        for n in &nodes {
            if !matches!(kind(n), "CXXConstructExpr" | "CallExpr" | "CXXMemberCallExpr" | "CXXTemporaryObjectExpr") {
                continue;
            }
            let qt = n
                .get("type")
                .and_then(|t| t.get("qualType"))
                .and_then(|q| q.as_str())
                .unwrap_or("");
            let Some(pos) = qt.find("Json") else { continue };
            let rest = &qt[pos + 4..];
            let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if name.is_empty() || !name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                continue;
            }
            let mut sub = Vec::new();
            walk(n, &mut sub);
            let has_true = sub.iter().any(|x| {
                kind(x) == "CXXBoolLiteralExpr" && x.get("value").and_then(|v| v.as_bool()) == Some(true)
            });
            if has_true && !matches!(name.as_str(), "Value" | "Bool" | "String" | "Number" | "Null" | "Object" | "Array" | "True" | "False" | "able") {
                acc.insert(format!("Json{name}"));
            }
        }
        acc.into_iter().collect()
    };

    let mut dependencies = Vec::new();
    collect_dependencies(&arr, helpers, consts, &|v| line_of(v), &mut dependencies);
    let callback_result_types: Vec<String> = {
        let mut acc = BTreeSet::new();
        for n in &nodes {
            if kind(n) == "CXXMethodDecl"
                && n.get("name").and_then(|v| v.as_str()) == Some("on_result")
            {
                let mut sub = Vec::new();
                walk(n, &mut sub);
                for x in &sub {
                    // Downcasts inside on_result bodies name the
                    // concrete result type: move_object_as<td_api::X>
                    // calls and static_cast<const td_api::X *>.
                    let is_downcast = kind(x) == "CXXStaticCastExpr"
                        || callee_name(x).as_deref() == Some("move_object_as");
                    if is_downcast {
                    let qt_any = x
                        .get("type")
                        .and_then(|t| t.get("qualType"))
                        .and_then(|q| q.as_str())
                        .unwrap_or("");
                    for name in td_api_type_names(qt_any) {
                        if name != "Function" && name != "Object" && name != "error" {
                            acc.insert(name);
                        }
                    }
                    }
                    if kind(x) == "ParmVarDecl" {
                        let qt = x
                            .get("type")
                            .and_then(|t| t.get("qualType"))
                            .and_then(|q| q.as_str())
                            .unwrap_or("");
                        for name in td_api_type_names(qt) {
                            if name != "Function" && name != "Object" && name != "error" {
                                acc.insert(name);
                            }
                        }
                    }
                }
            }
        }
        acc.into_iter().collect()
    };
    // Scalar answer shapes: answer_query(...) first arguments
    // wrapping JsonTrue / VirtuallyJsonableString / JsonString /
    // VirtuallyJsonableInt constructions evidence documented
    // bool/string/integer returns. Restricted to the first-arg
    // subtree so serializer field JsonTrue()s never count.
    let answer_kinds: Vec<String> = {
        let mut acc = BTreeSet::new();
        for n in &nodes {
            if callee_name(n).as_deref() != Some("answer_query") {
                continue;
            }
            let first_arg = n
                .get("inner")
                .and_then(|i| i.as_array())
                .and_then(|a| a.get(1));
            let Some(first_arg) = first_arg else { continue };
            let mut sub = Vec::new();
            walk(first_arg, &mut sub);
            for x in sub {
                let qt = x
                    .get("type")
                    .and_then(|t| t.get("qualType"))
                    .and_then(|q| q.as_str())
                    .unwrap_or("");
                let cn = callee_name(x).unwrap_or_default();
                if sig_has_token(qt, "JsonTrue") || cn == "JsonTrue" {
                    acc.insert("true".to_string());
                } else if sig_has_token(qt, "VirtuallyJsonableString") || sig_has_token(qt, "JsonString") || cn == "VirtuallyJsonableString" || cn == "JsonString" {
                    acc.insert("string".to_string());
                } else if sig_has_token(qt, "VirtuallyJsonableInt") || sig_has_token(qt, "JsonInt") || cn == "VirtuallyJsonableInt" || cn == "JsonInt" {
                    acc.insert("int".to_string());
                }
            }
        }
        acc.into_iter().collect()
    };
    HandlerFacts {
        dump_ok,
        reads: arg_reads,
        rejects,
        delegates: delegates.into_iter().collect(),
        request_types: request_types.into_iter().collect(),
        response_serializers: response_serializers.into_iter().collect(),
        dependencies,
        callbacks: callbacks.into_iter().collect(),
        callback_result_types,
        answer_kinds,
        primary_request_types: primary_request_types.into_iter().collect(),
        primary_constructions,
        dispatch_edges,
        call_sigs,
        gate_fields,
        converted_fields,
        full_mode_serializers,
    }
}

/// Discover Client member functions whose bodies both dispatch
/// on `query->method() == "name"` string comparisons and call
/// `answer_query` (update-dispatch flows such as
/// on_message_send_succeeded, Client.cpp:14261/14278). Answers
/// in those functions are attributed per comparison branch in
/// `dispatch_answers_from_objs`.
fn dispatch_answer_functions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut search = 0usize;
    while let Some(pos) = text[search..].find("Client::") {
        let abs = search + pos;
        search = abs + 7;
        // Definition-line prefix check: no `=`/`return`/`(` before
        // Client:: on this line, and not a class definition.
        let line_start = text[..abs].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let prefix = &text[line_start..abs];
        if prefix.contains('=') || prefix.contains("return") || prefix.contains('(') || prefix.trim_start().starts_with("class") {
            continue;
        }
        let rest = &text[abs + 8..];
        let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if name.is_empty() || name == "Client" || out.contains(&name) {
            continue;
        }
        // Find the parameter list close, then the body opening
        // brace; a `;` first means declaration, not definition.
        let after_name = abs + 8 + name.len();
        let Some(open_paren) = text[after_name..].find('(').map(|i| after_name + i) else { continue };
        let mut depth = 0i32;
        let mut close_paren: Option<usize> = None;
        for (i, ch) in text[open_paren..].char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close_paren = Some(open_paren + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(cp) = close_paren else { continue };
        let mut body_start: Option<usize> = None;
        for (i, ch) in text[cp..].char_indices() {
            match ch {
                '{' => {
                    body_start = Some(cp + i);
                    break;
                }
                ';' => break,
                _ => {}
            }
            if i > 400 {
                break;
            }
        }
        let Some(bs) = body_start else { continue };
        // Brace-match the body.
        let mut depth = 0i32;
        let mut end: Option<usize> = None;
        for (i, ch) in text[bs..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(bs + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(be) = end else { continue };
        let body = &text[bs..=be];
        if body.contains("method() == \"") && body.contains("answer_query(") {
            out.push(name);
        }
    }
    out
}

/// Attribute Json* serializer constructions in method-name
/// dispatch functions: for each IfStmt whose condition compares
/// `method()` against string literals, constructions in the
/// then-branch are answers for exactly those method names.
fn dispatch_answers_from_objs(objs: &[Value]) -> BTreeMap<String, BTreeSet<String>> {
    const TD_INFRA_JSON: &[&str] = &[
        "JsonObject", "JsonValue", "JsonBool", "JsonTrue", "JsonString", "JsonArray",
        "JsonNumber", "JsonNull", "Jsonable", "JsonValueScope", "JsonObjectScope",
    ];
    let arr = Value::Array(objs.to_vec());
    let mut nodes = Vec::new();
    walk(&arr, &mut nodes);
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for n in &nodes {
        if kind(n) != "IfStmt" {
            continue;
        }
        let Some(inner) = n.get("inner").and_then(|i| i.as_array()) else { continue };
        let (Some(cond), Some(then_branch)) = (inner.first(), inner.get(1)) else { continue };
        // Method names compared in the condition.
        let mut cond_nodes = Vec::new();
        walk(cond, &mut cond_nodes);
        let mut method_names: Vec<String> = Vec::new();
        for c in &cond_nodes {
            // String comparisons on Slice/tstring method() results
            // appear as CXXOperatorCallExpr (operator==), synthetic
            // fixtures as BinaryOperator with opcode "==".
            let is_cmp = (kind(c) == "BinaryOperator"
                && c.get("opcode").and_then(|v| v.as_str()) == Some("=="))
                || kind(c) == "CXXOperatorCallExpr";
            if is_cmp {
                let mut sub = Vec::new();
                walk(c, &mut sub);
                let compares_method = sub.iter().any(|x| callee_name(x).as_deref() == Some("method"));
                if compares_method {
                    for x in &sub {
                        if let Some(lit) = str_lit(x) {
                            method_names.push(lit);
                        }
                    }
                }
            }
        }
        if method_names.is_empty() {
            continue;
        }
        // Json* constructions in the then-branch.
        let mut then_nodes = Vec::new();
        walk(then_branch, &mut then_nodes);
        let mut sers: BTreeSet<String> = BTreeSet::new();
        for x in &then_nodes {
            if !matches!(kind(x), "CXXConstructExpr" | "CXXTemporaryObjectExpr") {
                continue;
            }
            let qt = x
                .get("type")
                .and_then(|t| t.get("qualType"))
                .and_then(|q| q.as_str())
                .unwrap_or("");
            let mut idx = 0;
            let bytes = qt.as_bytes();
            while idx + 4 <= bytes.len() {
                if &qt[idx..idx + 4] == "Json" {
                    let rest = &qt[idx + 4..];
                    let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    let full = format!("Json{name}");
                    if !name.is_empty()
                        && name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                        && !TD_INFRA_JSON.contains(&full.as_str())
                    {
                        sers.insert(full);
                    }
                    idx += 4 + name.len();
                } else {
                    idx += 1;
                }
            }
        }
        for mname in method_names {
            out.entry(mname).or_default().extend(sers.iter().cloned());
        }
    }
    out
}

/// First-parameter type family used for overload selection
/// (mirrors the helper-signature grouping): distinguishes
/// Query* / JsonValue / JsonObject / Slice overloads.
fn first_param_family(qt: &str) -> &'static str {
    // Token-aware (like is_query_type): substrings inside longer
    // identifiers (MyJsonValueWrapper, ByteSliceParser) must not
    // claim a family.
    let has_token = |name: &str| {
        qt.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|t| t == name)
    };
    if has_token("JsonValue") {
        "jsonvalue"
    } else if has_token("JsonObject") {
        "jsonobject"
    } else if is_query_type(qt) {
        "query"
    } else if has_token("Slice") {
        "slice"
    } else {
        "other"
    }
}

/// Overload key: (decl_name, first-param family, normalized
/// full typesig).
type OverloadKey = (String, String, String);

/// Select cache entries to merge for `callee` given recorded
/// call sites ((typesig, families, arg0_family) triples).
/// Sibling entries (decl_name != callee, swept into the dump
/// by the fuzzy filter) always merge, preserving historical
/// attribution. Named overloads narrow by tier, never wider
/// than the previous family-only rule: exact typesig match,
/// then per-arg family-prefix match (defaulted trailing args
/// omitted at callsites), then first-arg family. Empty tier
/// falls through; a tier covering all named entries merges
/// all named entries.
fn select_overload_indices(
    keys: &[OverloadKey],
    callee: &str,
    sites: &[(String, String, String)],
    entry_sites: &[Vec<(String, String, String)>],
) -> Vec<usize> {
    let named: Vec<usize> = keys.iter().enumerate().filter(|(_, k)| k.0 == callee).map(|(i, _)| i).collect();
    let siblings: Vec<usize> = keys.iter().enumerate().filter(|(_, k)| k.0 != callee).map(|(i, _)| i).collect();
    if named.is_empty() {
        return (0..keys.len()).collect();
    }
    let entry_families = |ts: &str| -> String {
        if ts.is_empty() {
            String::new()
        } else {
            ts.split('+').map(first_param_family).collect::<Vec<_>>().join("+")
        }
    };
    let matches_exact = |idx: usize, site: &(String, String, String)| -> bool {
        !keys[idx].2.is_empty() && !site.0.is_empty() && site.0 == keys[idx].2
    };
    let matches_prefix = |idx: usize, site: &(String, String, String)| -> bool {
        if site.1.is_empty() {
            return false;
        }
        let ef = entry_families(&keys[idx].2);
        ef == site.1 || ef.starts_with(&format!("{}+", site.1))
    };
    let matches_family = |idx: usize, site: &(String, String, String)| -> bool {
        site.2 == keys[idx].1
    };
    // A tier may narrow only when it accounts for EVERY call
    // site of this callee (sites whose discriminating fields
    // are present). Partial coverage falls through to the next
    // tier: one exact-matching overload must not exclude a
    // sibling reached through an unmatched site shape (e.g.
    // remove_reference-wrapped lambda argument types).
    let tier_ok = |pred: &dyn Fn(usize, &(String, String, String)) -> bool, applicable: &dyn Fn(&(String, String, String)) -> bool| -> Option<Vec<usize>> {
        let relevant: Vec<&(String, String, String)> = sites.iter().filter(|st| applicable(st)).collect();
        if relevant.is_empty() {
            return None;
        }
        if !relevant.iter().all(|st| named.iter().any(|&i| pred(i, st))) {
            return None;
        }
        Some(named.iter().copied().filter(|&i| relevant.iter().any(|st| pred(i, st))).collect())
    };
    let exact = tier_ok(&|i, st| matches_exact(i, st), &|st| !st.0.is_empty());
    let prefix = tier_ok(&|i, st| matches_prefix(i, st), &|st| !st.1.is_empty());
    let family_named: Vec<usize> = named
        .iter()
        .copied()
        .filter(|&i| sites.iter().any(|st| matches_family(i, st)))
        .collect();
    let mut chosen: Vec<usize> = exact
        .or(prefix)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            if family_named.is_empty() {
                named.clone()
            } else {
                family_named.clone()
            }
        });
    // Self-delegation closure: an overload delegating to a
    // sibling overload of the same name (get_input_media
    // JsonValue -> JsonObject) must pull the sibling in even
    // though merge visits each callee name once. Closure over
    // the selected entries' own call sites, exact/prefix match.
    for _round in 0..4 {
        let mut added: Vec<usize> = Vec::new();
        for &i in &chosen.clone() {
            if let Some(css) = entry_sites.get(i) {
                for st in css {
                    for &cand in &named {
                        if !chosen.contains(&cand) && (matches_exact(cand, st) || matches_prefix(cand, st)) {
                            added.push(cand);
                        }
                    }
                }
            }
        }
        if added.is_empty() {
            break;
        }
        for a in added {
            if !chosen.contains(&a) {
                chosen.push(a);
            }
        }
    }
    let mut out = siblings;
    out.extend(chosen);
    out.sort_unstable();
    out.dedup();
    out
}
/// Split a delegate dump into per-overload body definitions,
/// grouped by (arity, first-param family, normalized typesig).
/// Returns (family, decls) groups; empty when no definition
/// with a body exists for `name` (caller falls back to merged
/// facts, preserving prior behavior).
fn overload_groups(objs: &[Value]) -> Vec<((String, String, String), Vec<Value>)> {
    let mut by_sig: BTreeMap<(String, usize, String, String), Vec<Value>> = BTreeMap::new();
    for n in objs {
        let Some(decl_name) = n.get("name").and_then(|v| v.as_str()) else { continue };
        let Some(inner) = n.get("inner").and_then(|i| i.as_array()) else { continue };
        if !inner.iter().any(|c| kind(c) == "CompoundStmt") {
            continue;
        }
        let arity = inner.iter().filter(|c| kind(c) == "ParmVarDecl").count();
        let family = inner
            .iter()
            .find(|c| kind(c) == "ParmVarDecl")
            .and_then(|pp| pp.get("type"))
            .and_then(|t| t.get("qualType"))
            .and_then(|q| q.as_str())
            .map(|q| first_param_family(q).to_string())
            .unwrap_or_else(|| "none".to_string());
        let typesig: String = inner
            .iter()
            .filter(|c| kind(c) == "ParmVarDecl")
            .filter_map(|pp| pp.get("type").and_then(|t| t.get("qualType")).and_then(|q| q.as_str()))
            .map(normalize_type_sig)
            .collect::<Vec<_>>()
            .join("+");
        by_sig.entry((decl_name.to_string(), arity, family, typesig)).or_default().push(n.clone());
    }
    by_sig
        .into_iter()
        .map(|((decl_name, _arity, family, ts), decls)| ((decl_name, family, ts), decls))
        .collect()
}

/// Per-overload facts for a delegate: overloads of the same
/// name (e.g. Query* vs JsonValue&& parsers) must not merge
/// their arg reads/gates/constructions; the merge site selects
/// the overloads matching the call sites' first-arg families.
fn handler_facts_overloads(
    ctx: &Ctx,
    handler: &str,
    helpers: &HashMap<String, String>,
    consts: &BTreeMap<String, i64>,
) -> Vec<((String, String, String), HandlerFacts, Vec<String>)> {
    let filter = format!("Client::{handler}");
    match ctx.dump(&filter) {
        Ok(objs) => {
            let groups = overload_groups(&objs);
            if groups.is_empty() {
                vec![(((String::new(), String::new(), String::new())), handler_facts_from_objs_cm(&objs, helpers, consts, &|v| ctx.line_at(v), &ctx.client_methods, true), Vec::new())]
            } else {
                groups
                    .into_iter()
                    .map(|(key, decls)| {
                        (key, handler_facts_from_objs_cm(&decls, helpers, consts, &|v| ctx.line_at(v), &ctx.client_methods, true), Vec::new())
                    })
                    .collect()
            }
        }
        Err(e) => vec![(((String::new(), String::new(), String::new())), handler_facts_from_objs_cm(&[], helpers, consts, &|v| ctx.line_at(v), &ctx.client_methods, false), vec![format!("delegate {handler}: dump failed: {e}")])],
    }
}

fn handler_facts(
    ctx: &Ctx,
    handler: &str,
    helpers: &HashMap<String, String>,
    consts: &BTreeMap<String, i64>,
) -> (HandlerFacts, Vec<String>) {
    // on_cmd special cases (close/logout) live in Client::on_cmd;
    // both branches use TdOnOkQueryCallback (bool evidence).
    let filter = if let Some(_name) = handler.strip_prefix("on_cmd-special-case:") {
        "Client::on_cmd".to_string()
    } else {
        format!("Client::{handler}")
    };
    match ctx.dump(&filter) {
        Ok(objs) => (
            handler_facts_from_objs_cm(&objs, helpers, consts, &|v| ctx.line_at(v), &ctx.client_methods, true),
            Vec::new(),
        ),
        Err(e) => (
            HandlerFacts {
                dump_ok: false,
                reads: vec![],
                rejects: vec![],
                delegates: vec![],
                request_types: vec![],
                response_serializers: vec![],
                dependencies: vec![],
                callbacks: vec![],
                callback_result_types: vec![],
                answer_kinds: vec![],
                primary_request_types: vec![],
                primary_constructions: vec![],
                dispatch_edges: vec![],
                call_sigs: vec![],
                gate_fields: vec![],
                converted_fields: vec![],
                full_mode_serializers: vec![],
            },
            vec![format!("handler {handler}: dump failed: {e}")],
        ),
    }
}

fn const_value_of(v: &Value) -> Option<String> {
    // Peel casts/materializations/bind temporaries to the root
    // expression; only a literal root (or JsonTrue/JsonBool of a
    // literal) is a constant discriminator value. Literals nested
    // inside larger expressions (indexes, nested constructions,
    // __FILE__ expansions) are NOT constants of this field.
    let mut cur = v;
    loop {
        match kind(cur) {
            "ImplicitCastExpr" | "MaterializeTemporaryExpr" | "CXXBindTemporaryExpr"
            | "ParenExpr" => {
                let inner = cur.get("inner").and_then(|i| i.as_array())?;
                cur = inner.first()?;
            }
            _ => break,
        }
    }
    if kind(cur) == "ConditionalOperator" {
        let inner: Vec<&Value> = cur
            .get("inner")
            .and_then(|i| i.as_array())
            .map(|a| a.iter().collect())
            .unwrap_or_default();
        if inner.len() >= 3 {
            let a = const_value_of(inner[1]);
            let b = const_value_of(inner[2]);
            return match (a, b) {
                (Some(a), Some(b)) => Some(format!("{a}|{b}")),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
        }
        return None;
    }
    match kind(cur) {
        "StringLiteral" => str_lit(cur),
        "IntegerLiteral" | "FloatingLiteral" | "CXXBoolLiteralExpr" => {
            cur.get("value").and_then(|x| x.as_str()).map(|s| s.to_string())
        }
        "CallExpr" | "CXXMemberCallExpr" | "CXXConstructExpr" | "CXXTemporaryObjectExpr" => {
            let qt = cur
                .get("type")
                .and_then(|t| t.get("qualType"))
                .and_then(|q| q.as_str())
                .unwrap_or("");
            if sig_has_token(qt, "JsonTrue") {
                return Some("true".to_string());
            }
            if sig_has_token(qt, "JsonBool") {
                let inner: Vec<&Value> = cur
                    .get("inner")
                    .and_then(|i| i.as_array())
                    .map(|a| a.iter().collect())
                    .unwrap_or_default();
                return inner.iter().skip(1).find_map(|a| const_value_of(a));
            }
            let callee = callee_name(cur).unwrap_or_default();
            if callee == "JsonTrue" {
                return Some("true".to_string());
            }
            None
        }
        _ => None,
    }
}

fn arg_root_is_string_literal(a: &Value) -> bool {
    let mut cur = a;
    loop {
        match kind(cur) {
            "ImplicitCastExpr" | "MaterializeTemporaryExpr" | "CXXBindTemporaryExpr"
            | "ParenExpr" => {
                let inner = match cur.get("inner").and_then(|i| i.as_array()) {
                    Some(i) => i,
                    None => return false,
                };
                match inner.first() {
                    Some(n) => cur = n,
                    None => return false,
                }
            }
            "CXXConstructExpr" | "CXXTemporaryObjectExpr" => {
                let inner: Vec<&Value> = cur
                    .get("inner")
                    .and_then(|i| i.as_array())
                    .map(|a| a.iter().collect())
                    .unwrap_or_default();
                return inner.iter().skip(1).any(|x| arg_root_is_string_literal(x));
            }
            "StringLiteral" => return true,
            _ => return false,
        }
    }
}

fn collect_object_writes(
v: &Value,
conds: &mut Vec<u64>,
out: &mut Vec<SerializerField>,
line_of: &dyn Fn(&Value) -> Option<u64>,
via: &str,
) {
    match v {
        Value::Object(_) => {
            let k = kind(v);
            if k == "IfStmt" {
                let inner: Vec<&Value> = v.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                if let Some(cond) = inner.first() {
                    conds.push(line_of(cond).unwrap_or(0));
                    for child in inner.iter().skip(1) {
                        collect_object_writes(child, conds, out, line_of, via);
                    }
                    conds.pop();
                    return;
                }
            }
                let is_object_write = matches!(k, "CallExpr" | "CXXMemberCallExpr" | "CXXOperatorCallExpr") && {
                    let inner0 = v.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first());
                    match inner0 {
                        Some(cal) => {
                            let mut sub = Vec::new();
                            walk(cal, &mut sub);
                            sub.iter().any(|x| {
                                kind(x) == "DeclRefExpr"
                                    && (decl_ref_name(x).as_deref() == Some("object")
                                        || (decl_ref_name(x).as_deref() == Some("operator()")
                                            && (x.get("type")
                                                .and_then(|t| t.get("qualType"))
                                                .and_then(|q| q.as_str())
                                                .is_some_and(|q| sig_has_token(q, "JsonObjectScope"))
                                                || [1usize, 2].iter().any(|idx| {
                                                    v.get("inner").and_then(|i| i.as_array()).and_then(|a| a.get(*idx)).is_some_and(arg_root_is_string_literal)
                                                }))))
                            })
                        }
                        None => false,
                    }
                };
            if is_object_write {
                let inner: Vec<&Value> = v.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                if let Some(field) = inner.iter().skip(1).find_map(|a| {
                    let mut sub = Vec::new();
                    walk(a, &mut sub);
                    sub.iter().find(|x| kind(x) == "StringLiteral").and_then(|s| str_lit(s))
                }) {
                    let const_value = inner.last().copied().and_then(const_value_of);
                    out.push(SerializerField { key: field, line: line_of(v), conditions: conds.clone(), const_value, via: via.to_string() });
                }
            }
            if let Value::Object(m) = v {
                for x in m.values() {
                    collect_object_writes(x, conds, out, line_of, via);
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                collect_object_writes(x, conds, out, line_of, via);
            }
        }
        _ => {}
    }
}

fn serializer_fields_from_objs(
    objs: &[Value],
    class: &str,
    line_of: &dyn Fn(&Value) -> Option<u64>,
) -> (Vec<SerializerField>, bool, String) {

    let mut all_nodes: Vec<&Value> = Vec::new();
    for o in objs {
        walk(o, &mut all_nodes);
    }
    let target = all_nodes
        .iter()
        .find(|n| {
            kind(n) == "CXXRecordDecl"
                && n.get("name").and_then(|v| v.as_str()) == Some(class)
                && n.get("inner")
                    .and_then(|i| i.as_array())
                    .is_some_and(|a| !a.is_empty())
        })
        .map(|n| (*n).clone());
    let store_kind = {
        let mut knd = "other";
        let scoped: Vec<&Value> = match &target {
            Some(record) => {
                let mut v = Vec::new();
                walk(record, &mut v);
                v
            }
            None => Vec::new(),
        };
        for n in &scoped {
            if matches!(kind(n), "CallExpr" | "CXXMemberCallExpr" | "CXXOperatorCallExpr") {
                if let Some(c) = callee_name(n) {
                    if c == "enter_object" {
                        knd = "object";
                    } else if c == "enter_array" && knd == "other" {
                        knd = "array";
                    } else if c.starts_with("json_store_") && knd == "other" {
                        knd = "delegating";
                    }
                }
            }
        }
        knd.to_string()
    };
    let mut out = Vec::new();
    match target {
        Some(record) => {
            collect_object_writes(&record, &mut Vec::new(), &mut out, line_of, "");
            // Out-of-line store definitions write fields the
            // record subtree never contains (JsonRichBlock align,
            // JsonRichMessageButton text, ...).
            for def in out_of_line_store_defs(objs, class) {
                collect_object_writes(&def, &mut Vec::new(), &mut out, line_of, "");
            }
            (out, true, store_kind)
        }
        None => (out, false, store_kind),
    }
}

/// Out-of-line `store` definitions belonging to `class`:
/// top-level CXXMethodDecl roots whose previousDecl id or
/// mangledName matches the in-record store declaration
/// (JsonRichMessageButton/JsonRichBlock define store outside
/// the record; scoping to the record alone drops their fields).
fn out_of_line_store_defs<'a>(objs: &'a [Value], class: &str) -> Vec<&'a Value> {
    let mut all_nodes: Vec<&Value> = Vec::new();
    for o in objs {
        walk(o, &mut all_nodes);
    }
    let target = all_nodes.iter().find(|n| {
        kind(n) == "CXXRecordDecl"
            && n.get("name").and_then(|v| v.as_str()) == Some(class)
            && n.get("inner")
                .and_then(|i| i.as_array())
                .is_some_and(|a| !a.is_empty())
    });
    let Some(target) = target else { return Vec::new() };
    let mut scoped = Vec::new();
    walk(target, &mut scoped);
    let decl = scoped.iter().find(|n| {
        kind(n) == "CXXMethodDecl"
            && n.get("name").and_then(|v| v.as_str()) == Some("store")
    });
    let (decl_id, decl_mangled): (Option<String>, Option<String>) = match decl {
        Some(d) => (
            d.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()),
            d.get("mangledName").and_then(|v| v.as_str()).map(|s| s.to_string()),
        ),
        None => (None, None),
    };
    if decl_id.is_none() && decl_mangled.is_none() {
        return Vec::new();
    }
    objs.iter()
        .filter(|o| {
            kind(o) == "CXXMethodDecl"
                && o.get("name").and_then(|v| v.as_str()) == Some("store")
                && o.get("inner")
                    .and_then(|i| i.as_array())
                    .is_some_and(|a| a.iter().any(|c| kind(c) == "CompoundStmt"))
                && ((decl_id.is_some()
                    && o.get("previousDecl").and_then(|v| v.as_str()) == decl_id.as_deref())
                    || (decl_mangled.is_some()
                        && o.get("mangledName").and_then(|v| v.as_str())
                            == decl_mangled.as_deref()))
        })
        .collect()
}

/// Scoped subtrees of a serializer: its record plus any
/// out-of-line store definitions attributed to it. Borrows `objs`
/// (no subtree clones; callers keep `objs` alive while using these).
fn scoped_serializer_subtrees<'a>(objs: &'a [Value], class: &str) -> Vec<&'a Value> {
    let mut all_nodes: Vec<&Value> = Vec::new();
    for o in objs {
        walk(o, &mut all_nodes);
    }
    let target = all_nodes.iter().find(|n| {
        kind(n) == "CXXRecordDecl"
            && n.get("name").and_then(|v| v.as_str()) == Some(class)
            && n.get("inner")
                .and_then(|i| i.as_array())
                .is_some_and(|a| !a.is_empty())
    });
    let Some(target) = target else { return Vec::new() };
    let mut out = vec![*target];
    out.extend(out_of_line_store_defs(objs, class));
    out
}

/// Fields written by a json_store_* delegate under PARAMETER
/// keys (object(user_field_name, ...) in
/// json_store_message_sender): substitute each call site's
/// string-literal argument at the parameter position.
fn variable_key_fields(
    delegate_objs: &[Value],
    scoped_nodes: &[&Value],
    dname: &str,
    line_of: &dyn Fn(&Value) -> Option<u64>,
) -> Vec<SerializerField> {
    let mut all: Vec<&Value> = Vec::new();
    for o in delegate_objs {
        walk(o, &mut all);
    }
    let def = all.iter().find(|n| {
        kind(n) == "CXXMethodDecl"
            && n.get("name").and_then(|v| v.as_str()) == Some(dname)
            && n.get("inner")
                .and_then(|i| i.as_array())
                .is_some_and(|a| a.iter().any(|c| kind(c) == "CompoundStmt"))
    });
    let Some(def) = def else { return Vec::new() };
    let def_inner: Vec<&Value> = def.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    let params: Vec<String> = def_inner
        .iter()
        .filter(|c| kind(c) == "ParmVarDecl")
        .map(|p| p.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string())
        .collect();
    let param_is_slice: Vec<bool> = def_inner
        .iter()
        .filter(|c| kind(c) == "ParmVarDecl")
        .map(|p| {
            p.get("type")
                .and_then(|t| t.get("qualType"))
                .and_then(|q| q.as_str())
                .is_some_and(|q| {
                    sig_has_token(q, "Slice")
                        || sig_has_token(q, "MutableSlice")
                        || sig_has_token(q, "CSlice")
                        || sig_has_token(q, "MutableCSlice")
                })
        })
        .collect();
    if params.is_empty() {
        return Vec::new();
    }
    // Parameter indices used as object() keys inside the delegate,
    // with the enclosing branch conditions (IfStmt line / switch
    // case line) recorded per write site. Restricted to genuine
    // JsonObjectScope writes (operator() on the scope param) so
    // unrelated parameter references (logging `source`,
    // comparisons) never become variable keys.
    let mut var_writes: Vec<(usize, Vec<u64>)> = Vec::new();
    fn visit_var_writes(
        v: &Value,
        conds: &[u64],
        params: &[String],
        param_is_slice: &[bool],
        line_of: &dyn Fn(&Value) -> Option<u64>,
        out: &mut Vec<(usize, Vec<u64>)>,
    ) {
        if kind(v) == "IfStmt" {
            let inner: Vec<&Value> = v.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
            if let (Some(cond), Some(then_b)) = (inner.first(), inner.get(1)) {
                let mut c2: Vec<u64> = conds.to_vec();
                c2.push(line_of(cond).unwrap_or(0));
                visit_var_writes(cond, conds, params, param_is_slice, line_of, out);
                visit_var_writes(then_b, &c2, params, param_is_slice, line_of, out);
                if let Some(else_b) = inner.get(2) {
                    visit_var_writes(else_b, &c2, params, param_is_slice, line_of, out);
                }
                return;
            }
        }
        if kind(v) == "SwitchStmt" {
            let inner: Vec<&Value> = v.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
            let mut case_conds: Vec<u64> = conds.to_vec();
            for child in &inner {
                if kind(child) == "CompoundStmt" {
                    let stmts: Vec<&Value> = child.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                    let mut cur: Vec<u64> = conds.to_vec();
                    for st in stmts {
                        if matches!(kind(st), "CaseStmt" | "DefaultStmt") {
                            cur = conds.to_vec();
                            cur.push(line_of(st).unwrap_or(0));
                            case_conds = cur.clone();
                        }
                        visit_var_writes(st, &case_conds, params, param_is_slice, line_of, out);
                    }
                } else {
                    visit_var_writes(child, conds, params, param_is_slice, line_of, out);
                }
            }
            return;
        }
        if matches!(kind(v), "CallExpr" | "CXXMemberCallExpr" | "CXXOperatorCallExpr") {
            let callee_is_scope_write = {
                let mut csub = Vec::new();
                if let Some(cal) = v.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first()) {
                    walk(cal, &mut csub);
                }
                csub.iter().any(|x| {
                    (kind(x) == "DeclRefExpr" && decl_ref_name(x).as_deref() == Some("object"))
                        || (kind(x) == "DeclRefExpr"
                            && decl_ref_name(x).as_deref() == Some("operator()")
                            && x.get("type")
                                .and_then(|t| t.get("qualType"))
                                .and_then(|q| q.as_str())
                                .is_some_and(|q| sig_has_token(q, "JsonObjectScope")))
                })
            };
            if callee_is_scope_write {
                // CXXOperatorCallExpr (object(...) on JsonObjectScope):
                // inner = [callee, object_expr, explicit args...].
                let first_idx = if kind(v) == "CXXOperatorCallExpr" { 2 } else { 1 };
                if let Some(first_arg) = v.get("inner").and_then(|i| i.as_array()).and_then(|a| a.get(first_idx)) {
                    let mut sub = Vec::new();
                    walk(first_arg, &mut sub);
                    for x in &sub {
                        if kind(x) == "DeclRefExpr" {
                            if let Some(rname) = decl_ref_name(x) {
                                if let Some(idx) = params.iter().position(|p| p == &rname) {
                                    if param_is_slice.get(idx).copied().unwrap_or(false) {
                                        out.push((idx, conds.to_vec()));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        match v {
            Value::Object(m) => {
                for x in m.values() {
                    // Avoid double-descending IfStmt/SwitchStmt handled above
                    // (their children were visited with branch conds).
                    if kind(v) == "IfStmt" || kind(v) == "SwitchStmt" {
                        break;
                    }
                    visit_var_writes(x, conds, params, param_is_slice, line_of, out);
                }
            }
            Value::Array(a) => {
                for x in a {
                    visit_var_writes(x, conds, params, param_is_slice, line_of, out);
                }
            }
            _ => {}
        }
    }
    visit_var_writes(def, &[], &params, &param_is_slice, line_of, &mut var_writes);
    if var_writes.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for n in scoped_nodes {
        if callee_name(n).as_deref() != Some(dname) {
            continue;
        }
        let args: Vec<&Value> = n.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().skip(1).collect()).unwrap_or_default();
        for (pi, conds) in &var_writes {
            let Some(arg) = args.get(*pi) else { continue };
            let mut sub = Vec::new();
            walk(arg, &mut sub);
            if let Some(lit) = sub.iter().find(|x| kind(x) == "StringLiteral").and_then(|s| str_lit(s)) {
                out.push(SerializerField { key: lit, line: line_of(n), conditions: conds.clone(), const_value: None, via: dname.to_string() });
            }
        }
    }
    out
}

/// json_store_* callees inside the target serializer record and
/// its out-of-line store definition ONLY. Whole-dump collection
/// leaks sibling nested-class stores (e.g.
/// JsonUniqueGiftModel's json_store_rarity flattening rarity
/// fields into JsonUniqueGift's field set).
fn json_store_delegates_in(objs: &[Value], class: &str) -> Vec<String> {
    let subtrees = scoped_serializer_subtrees(objs, class);
    if subtrees.is_empty() {
        return Vec::new();
    }
    let mut scoped = Vec::new();
    for st in &subtrees {
        walk(st, &mut scoped);
    }
    let mut out: Vec<String> = Vec::new();
    for n in scoped {
        if matches!(kind(n), "CallExpr" | "CXXMemberCallExpr" | "CXXOperatorCallExpr") {
            if let Some(c) = callee_name(n) {
                if c.starts_with("json_store_") && !out.contains(&c) {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// Deserialize seed building a pruned `Value` tree: drops `loc` keys
/// and reduces `range`/`expansionLoc` subtrees via `prune_loc_value`
/// (retains exactly the keys line attribution may read, at any depth).
/// Method bodies are kept intact —
/// serializer walks visit writes in every method of the record.
struct PruneSeed;

impl<'de> DeserializeSeed<'de> for PruneSeed {
    type Value = Value;

    fn deserialize<D>(self, deserializer: D) -> Result<Value, D::Error>
    where
        D: serde::de::Deserializer<'de>,
    {
        deserializer.deserialize_any(PruneVisitor)
    }
}

struct PruneVisitor;

/// Prune a `range`/`expansionLoc` subtree to exactly the keys
/// `deep_loc` may read (line/offset at any depth, plus the structural
/// keys begin/end/expansionLoc/spellingLoc/includedLoc recursed into).
/// This preserves `line_at` results for every clang loc shape:
/// flat `begin.expansionLoc {line,offset}`, nested
/// `expansionLoc.begin.*`, and spelling variants alike.
/// In-memory equivalent of the PruneVisitor rules, for values already
/// parsed (refresh path): drop `loc` keys, prune range/expansionLoc
/// subtrees via `prune_loc_value`, keep everything else recursively.
fn prune_value_tree(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut out = serde_json::Map::new();
            for (k, val) in m {
                if k == "loc" {
                    continue;
                }
                let pv = prune_value_tree(val);
                let pv = if k == "range" || k == "expansionLoc" {
                    prune_loc_value(pv)
                } else {
                    pv
                };
                out.insert(k.clone(), pv);
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(prune_value_tree).collect()),
        other => other.clone(),
    }
}

fn prune_loc_value(v: Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut out = serde_json::Map::new();
            for (k, val) in m {
                if matches!(
                    k.as_str(),
                    "line" | "offset" | "begin" | "end" | "expansionLoc" | "spellingLoc" | "includedLoc"
                ) {
                    out.insert(k, prune_loc_value(val));
                }
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.into_iter().map(prune_loc_value).collect()),
        other => other,
    }
}

impl<'de> Visitor<'de> for PruneVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "any JSON value")
    }

    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(Value::Number(v.into()))
    }

    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(Value::Number(v.into()))
    }

    fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
        Ok(serde_json::Number::from_f64(v).map(Value::Number).unwrap_or(Value::Null))
    }

    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.to_string()))
    }

    fn visit_string<E>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v))
    }

    fn visit_none<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_some<D>(self, deserializer: D) -> Result<Value, D::Error>
    where
        D: serde::de::Deserializer<'de>,
    {
        PruneSeed.deserialize(deserializer)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut out = Vec::new();
        while let Some(elem) = seq.next_element_seed::<PruneSeed>(PruneSeed)? {
            out.push(elem);
        }
        Ok(Value::Array(out))
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut entries: Vec<(String, Value)> = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            if key == "loc" {
                let _ = map.next_value::<IgnoredAny>()?;
                continue;
            }
            let value = map.next_value_seed::<PruneSeed>(PruneSeed)?;
            let value = if key == "range" || key == "expansionLoc" {
                prune_loc_value(value)
            } else {
                value
            };
            entries.push((key, value));
        }
        // NOTE: method bodies are kept intact — collect_object_writes
        // walks every method of the record, and pruning non-store
        // bodies measurably dropped fields (caption et al. write
        // sites live outside `store`). Only loc/range data is pruned.
        let mut obj = serde_json::Map::new();
        for (k, v) in entries {
            obj.insert(k, v);
        }
        Ok(Value::Object(obj))
    }
}

struct CollectPrunedMatching<F: Fn(&Value) -> bool> {
    pred: F,
    out: Vec<Value>,
}

impl<'de, F: Fn(&Value) -> bool> Visitor<'de> for CollectPrunedMatching<F> {
    type Value = Vec<Value>;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "JSON array of AST nodes")
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<Self::Value, A::Error> {
        while let Some(elem) = seq.next_element_seed::<PruneSeed>(PruneSeed)? {
            if (self.pred)(&elem) {
                self.out.push(elem);
            }
        }
        Ok(std::mem::take(&mut self.out))
    }
}

/// Stream a cached dump element-by-element (pruned), retaining only
/// elements matching `pred`. The full dump tree is never materialized;
/// transient residency is one pruned element at a time. Falls back to
/// `Ctx::dump` (which writes the cache) when missing/refreshing.
fn stream_dump_pruned_matching(
    ctx: &Ctx,
    filter: &str,
    pred: impl Fn(&Value) -> bool,
) -> Result<Vec<Value>, String> {
    let cache = ctx.dump_cache_path(filter);
    if !cache.exists() || ctx.refresh {
        let _ = ctx.dump(filter)?;
    }
    let file = std::fs::File::open(&cache).map_err(|e| e.to_string())?;
    let reader = std::io::BufReader::new(file);
    let mut de = serde_json::Deserializer::from_reader(reader);
    let objs = de
        .deserialize_seq(CollectPrunedMatching { pred, out: Vec::new() })
        .map_err(|e| e.to_string())?;
    de.end().map_err(|e| e.to_string())?;
    Ok(objs)
}

fn streaming_scoped_subtrees(
    ctx: &Ctx,
    filter: &str,
    class: &str,
) -> Result<Vec<Value>, String> {
    let contains_record = |v: &Value| {
        let mut nodes: Vec<&Value> = Vec::new();
        walk(v, &mut nodes);
        nodes.iter().any(|n| {
            kind(n) == "CXXRecordDecl"
                && n.get("name").and_then(|x| x.as_str()) == Some(class)
                && n.get("inner")
                    .and_then(|i| i.as_array())
                    .is_some_and(|a| !a.is_empty())
        })
    };
    let records = stream_dump_pruned_matching(ctx, filter, contains_record)?;
    let Some(record) = records.into_iter().next() else {
        return Ok(Vec::new());
    };
    // Store-decl identifiers come from the target record's own subtree
    // only (mirrors out_of_line_store_defs scoping): a sibling record's
    // store decl inside the same retained element must not be picked.
    let mut record_nodes: Vec<&Value> = Vec::new();
    walk(&record, &mut record_nodes);
    let target_rec = record_nodes.iter().find(|n| {
        kind(n) == "CXXRecordDecl"
            && n.get("name").and_then(|x| x.as_str()) == Some(class)
            && n.get("inner")
                .and_then(|i| i.as_array())
                .is_some_and(|a| !a.is_empty())
    });
    let decl = target_rec.and_then(|rec| {
        let mut rec_nodes: Vec<&Value> = Vec::new();
        walk(rec, &mut rec_nodes);
        rec_nodes
            .into_iter()
            .find(|n| kind(n) == "CXXMethodDecl" && n.get("name").and_then(|v| v.as_str()) == Some("store"))
            .map(|d| d.clone())
    });
    let (decl_id, decl_mangled): (Option<String>, Option<String>) = match &decl {
        Some(d) => (
            d.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()),
            d.get("mangledName").and_then(|v| v.as_str()).map(|s| s.to_string()),
        ),
        None => (None, None),
    };
    let mut out = vec![record];
    if decl_id.is_none() && decl_mangled.is_none() {
        return Ok(out);
    }
    let defs = stream_dump_pruned_matching(ctx, filter, |v| {
        let mut nodes: Vec<&Value> = Vec::new();
        walk(v, &mut nodes);
        nodes.iter().any(|n| {
            kind(n) == "CXXMethodDecl"
                && n.get("name").and_then(|x| x.as_str()) == Some("store")
                && n.get("inner")
                    .and_then(|i| i.as_array())
                    .is_some_and(|a| a.iter().any(|c| kind(c) == "CompoundStmt"))
                && ((decl_id.is_some()
                    && n.get("previousDecl").and_then(|x| x.as_str()) == decl_id.as_deref())
                    || (decl_mangled.is_some()
                        && n.get("mangledName").and_then(|x| x.as_str())
                            == decl_mangled.as_deref()))
        })
    })?;
    out.extend(defs);
    Ok(out)
}

fn serializer_fields(ctx: &Ctx, class: &str) -> (Vec<SerializerField>, bool, String, Vec<String>) {
    let mut diags: Vec<String> = Vec::new();
    let mut found_any = false;
    let mut store_kind = "other".to_string();
    let mut out: Vec<SerializerField> = Vec::new();
    for filter in [format!("Client::{class}"), class.to_string()] {
        // Stream-extract only the scoped subtrees (pruned) from the
        // cached dump; the full dump tree is never materialized.
        let scoped = match streaming_scoped_subtrees(ctx, &filter, class) {
            Ok(v) => v,
            Err(e) => {
                diags.push(format!("serializer {class} filter {filter}: dump failed: {e}"));
                continue;
            }
        };
        if scoped.is_empty() {
            continue;
        }
        let (fields, found, k) = serializer_fields_from_objs(&scoped, class, &|v| ctx.line_at(v));
        if found {
            found_any = true;
            store_kind = k;
            out = fields;
            let delegate_names = json_store_delegates_in(&scoped, class);
            // Call-site nodes come from the target record + its
            // out-of-line defs only (not sibling records that happen
            // to share a retained template element).
            let scoped_subtrees = scoped_serializer_subtrees(&scoped, class);
            let mut scoped_nodes: Vec<&Value> = Vec::new();
            for st in &scoped_subtrees {
                walk(st, &mut scoped_nodes);
            }
            for dname in delegate_names {
                if let Ok(dobjs) = ctx.dump(&format!("Client::{dname}")) {
                    // Move (no clone) the delegate dump into the Array
                    // wrapper collect_object_writes expects.
                    let arr = Value::Array(dobjs);
                    collect_object_writes(&arr, &mut Vec::new(), &mut out, &|v| ctx.line_at(v), &dname);
                    if let Value::Array(items) = &arr {
                        for f in variable_key_fields(items, &scoped_nodes, &dname, &|v| ctx.line_at(v)) {
                            if let Some(existing) = out.iter_mut().find(|e: &&mut SerializerField| e.key == f.key) {
                                // Same key written at multiple sites: keep the
                                // first field but union the branch conditions so
                                // no write-site provenance is lost to dedup.
                                for c in f.conditions {
                                    if !existing.conditions.contains(&c) {
                                        existing.conditions.push(c);
                                    }
                                }
                            } else {
                                out.push(f);
                            }
                        }
                    }
                }
            }
            break;
        }
    }
    if !found_any {
        diags.push(format!("serializer {class}: definition record not found in dump"));
        return (out, false, store_kind, diags);
    }
    (out, true, store_kind, diags)
}

fn serializer_classes(client_h: &Path, client_cpp: &Path) -> Vec<String> {
    let mut set = BTreeSet::new();
    let extra: Vec<PathBuf> = [
        client_h.parent().map(|d| d.join("WebhookActor.h")),
        client_h.parent().map(|d| d.join("Query.h")),
    ]
    .into_iter()
    .flatten()
    .collect();
    for path in std::iter::once(client_h).chain(std::iter::once(client_cpp)).chain(extra.iter().map(|p| p.as_path())) {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        for tok in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if tok.starts_with("Json") && tok.len() > 4 && tok.chars().nth(4).is_some_and(|c| c.is_ascii_uppercase()) {
                set.insert(tok.to_string());
            }
        }
    }
    set.into_iter().collect()
}

fn git_head(dir: &Path) -> String {
    Command::new("git")
        .args(["-C", &dir.to_string_lossy(), "rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn parse_extractor_workers(raw: Option<String>) -> usize {
    // Default 4: repeated interleaved measurements on the pinned
    // corpus showed ~26% lower peak RSS than 8 workers (median
    // 656 vs 885 MiB) at ~15% wall cost (see docs/profiling.md).
    raw.and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n >= 1)
        .unwrap_or(4)
        .min(64)
}

fn extractor_workers() -> usize {
    // Peak RSS scales with concurrent dump residency; operators can
    // trade wall time for memory (see docs/profiling.md).
    parse_extractor_workers(std::env::var("TBA_EXTRACTOR_WORKERS").ok())
}

fn parallel_map<T, R, F>(items: Vec<T>, workers: usize, f: F) -> Vec<R>
where
    T: Send + Sync,
    R: Send,
    F: Fn(&T) -> R + Sync,
{
    if items.is_empty() {
        return vec![];
    }
    let results: std::sync::Mutex<Vec<R>> = std::sync::Mutex::new(Vec::new());
    let chunk_size = items.len().div_ceil(workers.max(1)).max(1);
    std::thread::scope(|scope| {
        for chunk in items.chunks(chunk_size) {
            let results = &results;
            let f = &f;
            scope.spawn(move || {
                let mut local = Vec::new();
                for item in chunk {
                    local.push(f(item));
                }
                results.lock().unwrap().extend(local);
            });
        }
    });
    results.into_inner().unwrap()
}

fn parse_status_rss(text: &str) -> (Option<u64>, Option<u64>) {
    let mut rss = None;
    let mut hwm = None;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("VmRSS:") {
            rss = v.split_whitespace().next().and_then(|n| n.parse().ok());
        } else if let Some(v) = line.strip_prefix("VmHWM:") {
            hwm = v.split_whitespace().next().and_then(|n| n.parse().ok());
        }
    }
    (rss, hwm)
}

/// Phase RSS/HWM snapshot (stderr) when TBA_EXTRACTOR_PROFILE_PHASES=1.
/// Silent by default; used to localize peak-residency phases.
fn phase_log(label: &str) {
    if std::env::var("TBA_EXTRACTOR_PROFILE_PHASES").ok().as_deref() != Some("1") {
        return;
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let (rss, hwm) = parse_status_rss(&status);
    eprintln!("[phase] {label} rss_kib={rss:?} hwm_kib={hwm:?}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get_arg = |flag: &str| -> Option<String> {
        args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
    };
    let root = PathBuf::from(
        get_arg("--root").unwrap_or_else(|| "target/research/p0-cpp".into()),
    );
    let out_path = PathBuf::from(
        get_arg("--out").unwrap_or_else(|| root.join("observed-ir.json").to_string_lossy().into_owned()),
    );
    let only = get_arg("--only");
    let stage = get_arg("--stage").unwrap_or_else(|| "all".into());
    let refresh = args.iter().any(|a| a == "--refresh");

    let server = root.join("telegram-bot-api");
    let client_cpp = server.join("telegram-bot-api/Client.cpp");
    let client_h = server.join("telegram-bot-api/Client.h");
    let db_path = root.join("build-server/compile_commands.json");

    let mut diagnostics: Vec<String> = Vec::new();
    let server_head = git_head(&server);
    let td_head = git_head(&server.join("td"));
    if server_head != SERVER_COMMIT {
        diagnostics.push(format!("server pin mismatch: {server_head} != {SERVER_COMMIT}"));
    }
    if td_head != TD_COMMIT {
        diagnostics.push(format!("td pin mismatch: {td_head} != {TD_COMMIT}"));
    }
    let _ = CLIENT_CPP_SHA256; // verified externally against manifest; see README

    let db_text = std::fs::read_to_string(&db_path).expect("compile_commands.json missing");
    let db: Value = serde_json::from_str(&db_text).expect("compile_commands parse");
    let entry = db
        .as_array()
        .expect("compile_commands array")
        .iter()
        .find(|e| {
            e.get("file").and_then(|f| f.as_str()).is_some_and(|f| {
                f.ends_with("Client.cpp") && f.contains("/telegram-bot-api/telegram-bot-api/")
            })
        })
        .expect("Client.cpp entry in compile DB")
        .clone();
    let cpp_bytes = std::fs::read(&client_cpp).unwrap_or_default();
    let mut line_starts = vec![0usize];
    for (i, b) in cpp_bytes.iter().enumerate() {
        if *b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    let client_methods = scan_client_method_names(&std::fs::read_to_string(&client_cpp).unwrap_or_default());
    let ctx = Ctx {
        root: root.clone(),
        dump_dir: root.join("cpp-extract-dumps"),
        entry_dir: entry.get("directory").and_then(|d| d.as_str()).unwrap_or("").to_string(),
        entry_args: compile_arguments(&entry),
        refresh,
        line_starts,
        client_methods,
    };

    let consts = const_table(&client_h, &client_cpp);
    println!("consts: {} {:?}", consts.len(), consts.keys().collect::<Vec<_>>());
    phase_log("consts");

    let mut inv = inventory(&ctx).expect("inventory extraction");
    // Special-cased methods dispatched by string compare in
    // Client::on_cmd (not in the methods_ table): textual scan
    // for `query->method() == "name"` with provenance line.
    {
        let text = std::fs::read_to_string(&client_cpp).unwrap_or_default();
        for (idx, line) in text.lines().enumerate() {
            for pat in ["query->method() == \"", "method() == \""] {
                if let Some(pos) = line.find(pat) {
                    let rest = &line[pos + pat.len()..];
                    if let Some(end) = rest.find('"') {
                        let name = &rest[..end];
                        if !name.is_empty()
                            && !inv.iter().any(|(n, _, _)| n == name)
                        {
                            inv.push((
                                name.to_string(),
                                format!("on_cmd-special-case:{name}"),
                                Some(idx as u64 + 1),
                            ));
                        }
                    }
                }
            }
        }
    }
    println!("inventory: {} registrations, {} unique handlers", inv.len(), inv.iter().map(|p| p.1.clone()).collect::<BTreeSet<_>>().len());
    phase_log("inventory");
    if stage == "inventory" {
        return;
    }

    let helper_names = discover_helpers(&client_h);
    let mut helpers_list: Vec<HelperFact> = Vec::new();
    let mut helper_kind: HashMap<String, String> = HashMap::new();
    for h in &helper_names {
        for f in classify_helper(&ctx, h, &mut diagnostics) {
            if f.kind == "dump-failed" || f.kind == "no-definition" {
                continue;
            }
            helper_kind.insert(f.name.clone(), f.kind.clone());
            helpers_list.push(f);
        }
    }
    println!("helpers: {} classified {:?}", helpers_list.len(), helpers_list.iter().map(|h| h.kind.clone()).collect::<BTreeSet<_>>());
    phase_log("helpers");
    if stage == "helpers" {
        return;
    }

    // Group registrations by handler.
    let mut by_handler: BTreeMap<String, Vec<(String, Option<u64>)>> = BTreeMap::new();
    for (name, handler, line) in &inv {
        by_handler.entry(handler.clone()).or_default().push((name.clone(), *line));
    }
    let mut methods: Vec<MethodFact> = Vec::new();
    let handler_filter: Vec<String> = by_handler
        .keys()
        .filter(|h| only.as_ref().is_none_or(|o| h.contains(o.as_str())))
        .cloned()
        .collect();
    println!("handlers to extract: {}", handler_filter.len());
    let handler_results = parallel_map(handler_filter.clone(), extractor_workers(), |handler| {
        let (facts, diags) = handler_facts(&ctx, handler, &helper_kind, &consts);
        (handler.clone(), facts, diags)
    });
    for (handler, facts, diags) in handler_results {
        diagnostics.extend(diags);
        for (reg_name, line) in &by_handler[&handler] {
            methods.push(MethodFact {
                callbacks: facts.callbacks.clone(),
                callback_result_types: vec![],
                answer_kinds: facts.answer_kinds.clone(),
                primary_request_types: facts.primary_request_types.clone(),
                primary_constructions: facts.primary_constructions.clone(),
                dispatch_edges: facts.dispatch_edges.clone(),
                call_sigs: facts.call_sigs.clone(),
                gate_fields: facts.gate_fields.clone(),
                converted_fields: facts.converted_fields.clone(),
                full_mode_serializers: facts.full_mode_serializers.clone(),
                registered_name: reg_name.clone(),
                handler: handler.clone(),
                provenance_line: *line,
                arg_reads: facts.reads.clone(),
                downstream_arg_reads: vec![],
                rejects: facts.rejects.clone(),
                delegates: facts.delegates.clone(),
                request_types: facts.request_types.clone(),
                direct_request_types: facts.request_types.clone(),
                response_serializers: facts.response_serializers.clone(),
                dependencies: facts.dependencies.clone(),
                tdlib_validation: vec![],
                handler_dump_ok: facts.dump_ok,
                closure_closed: false,
                unresolved_delegates: vec![],
            });
        }
    }
    // Downstream expansion (call-graph fixpoint): arg reads performed by
    // delegated Client methods (do_*, get_input_*, process_* calls)
    // reachable from each handler, attributed via the chain.
    {
        use std::collections::HashMap as StdMap;
        // (first-param family, facts tuple) per overload: same-name
        // overloads (Query* vs JsonValue&&) never merge facts.
        type FactsTuple = (Vec<Fact>, Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<PrimaryConstruction>, Vec<CallSig>, Vec<String>, Vec<DispatchEdge>);
        let mut fn_cache: StdMap<String, Vec<((String, String, String), FactsTuple)>> = StdMap::new();
        let mut failed_delegates: BTreeSet<String> = BTreeSet::new();
        let collect_delegates = |methods: &[MethodFact]| -> Vec<String> {
            let mut set = BTreeSet::new();
            for m in methods {
                for d in &m.delegates {
                    set.insert(d.clone());
                }
            }
            set.into_iter().collect()
        };
        // Fixpoint expansion: repeatedly expand delegates of
        // newly cached functions until closure or budget. Cycles
        // terminate via the cache key set; the budget boundary is
        // reported as a diagnostic, never silently dropped.
        let mut frontier: BTreeSet<String> = BTreeSet::new();
        for m in &methods {
            for d in &m.delegates {
                frontier.insert(d.clone());
            }
        }
        let mut wave = 0usize;
        while !frontier.is_empty() && wave < 32 && fn_cache.len() < 800 {
            wave += 1;
            let wanted: Vec<String> = frontier.iter().cloned().collect();
            frontier.clear();
            let results = parallel_map(wanted, extractor_workers(), |callee| {
                let overloads = handler_facts_overloads(&ctx, callee, &helper_kind, &consts);
                let dump_ok_any = overloads.iter().any(|(_, f, _)| f.dump_ok);
                let mut all_diags: Vec<String> = Vec::new();
                let mut entries: Vec<((String, String, String), FactsTuple)> = Vec::new();
                for (key, facts, diags) in overloads {
                    all_diags.extend(diags);
                    entries.push((key, (facts.reads, facts.delegates, facts.request_types, facts.response_serializers, facts.callbacks, facts.answer_kinds, facts.gate_fields, facts.converted_fields, facts.primary_constructions, facts.call_sigs, facts.full_mode_serializers, facts.dispatch_edges)));
                }
                (callee.clone(), entries, all_diags, dump_ok_any)
            });
            for (callee, entries, diags, dump_ok_any) in results {
                if !dump_ok_any {
                    failed_delegates.insert(callee.clone());
                }
                diagnostics.extend(diags);
                for (_key, (_reads, dels, _reqs, _sers, _cbs, _aks, _gfs, _cfs, _pcs, _css, _fms, _des)) in &entries {
                    for d in dels {
                        if !fn_cache.contains_key(d) {
                            frontier.insert(d.clone());
                        }
                    }
                }
                fn_cache.insert(callee, entries);
            }
        }
        if !frontier.is_empty() {
            diagnostics.push(format!(
                "{}: {} reachable functions not expanded (sample: {:?})", DOWNSTREAM_BUDGET_MSG,
                frontier.len(),
                frontier.iter().take(5).collect::<Vec<_>>()
            ));
        }
        let _ = collect_delegates(&methods);
        let global_downstream_closed = !diagnostics.iter().any(|d| d.contains(DOWNSTREAM_BUDGET_MSG));
        for m in &mut methods {
            let mut downstream: Vec<Fact> = Vec::new();
            let mut seen_keys: BTreeSet<String> = m.arg_reads.iter().map(|f| f.field.clone()).collect();
            // Pass 1: complete the method's call_sigs with every
            // call site reachable through delegate names (union
            // over overloads, discovery only), so overload
            // selection below sees all first-arg families instead
            // of whichever sites happened to merge first.
            {
                let mut name_queue: Vec<String> = m.delegates.clone();
                let mut name_visited: BTreeSet<String> = BTreeSet::new();
                while let Some(n) = name_queue.pop() {
                    if !name_visited.insert(n.clone()) {
                        continue;
                    }
                    if let Some(entries) = fn_cache.get(&n) {
                        for (_fam, t) in entries {
                            for cs in &t.9 {
                                if !m.call_sigs.contains(cs) {
                                    m.call_sigs.push(cs.clone());
                                }
                            }
                            for d in &t.1 {
                                name_queue.push(d.clone());
                            }
                        }
                    }
                }
                let mut unresolved: Vec<String> = name_visited
                    .iter()
                    .filter(|n| !fn_cache.contains_key(*n) || failed_delegates.contains(*n))
                    .cloned()
                    .collect();
                unresolved.sort();
                m.closure_closed =
                    m.handler_dump_ok && unresolved.is_empty() && global_downstream_closed;
                m.unresolved_delegates = unresolved;
            }
            let mut queue: Vec<(String, String)> = m.delegates.iter().map(|d| (d.clone(), d.clone())).collect();
            let mut visited: BTreeSet<String> = BTreeSet::new();
            while let Some((callee, via)) = queue.pop() {
                if !visited.insert(callee.clone()) {
                    continue;
                }
                // Overload selection (typesig tiers with
                // family fallback): sibling declarations swept
                // into the dump keep historical merged
                // attribution; named overloads narrow by exact
                // typesig, then family-prefix, then first-arg
                // family. Never narrower than the previous
                // family-only rule without typesig evidence.
                let selected_facts: Vec<&FactsTuple> = match fn_cache.get(&callee) {
                    Some(entries) => {
                        let keys: Vec<OverloadKey> = entries.iter().map(|(k, _)| k.clone()).collect();
                        let sites: Vec<(String, String, String)> = m
                            .call_sigs
                            .iter()
                            .filter(|cs| cs.callee == callee)
                            .map(|cs| {
                                (
                                    cs.typesig.clone(),
                                    cs.families.clone(),
                                    first_param_family(&cs.arg0_type).to_string(),
                                )
                            })
                            .collect();
                        let entry_sites: Vec<Vec<(String, String, String)>> = entries
                            .iter()
                            .map(|(_, t)| {
                                t.9.iter()
                                    .filter(|cs| cs.callee == callee)
                                    .map(|cs| {
                                        (
                                            cs.typesig.clone(),
                                            cs.families.clone(),
                                            first_param_family(&cs.arg0_type).to_string(),
                                        )
                                    })
                                    .collect()
                            })
                            .collect();
                        select_overload_indices(&keys, &callee, &sites, &entry_sites)
                            .iter()
                            .map(|&i| &entries[i].1)
                            .collect()
                    }
                    None => Vec::new(),
                };
                for (reads, dels, reqs, sers, cbs, aks, gfs, cfs, pcs, css, fms, des) in selected_facts {
                    // Delegate-reachable callbacks (e.g. copyMessage
                    // -> do_send_message -> TdOnSendMessageCallback)
                    // seed the callback BFS below.
                    for cb in cbs {
                        if !m.callbacks.contains(cb) {
                            m.callbacks.push(cb.clone());
                        }
                    }
                    for ak in aks {
                        if !m.answer_kinds.contains(ak) {
                            m.answer_kinds.push(ak.clone());
                        }
                    }
                    for fm in fms {
                        if !m.full_mode_serializers.contains(fm) {
                            m.full_mode_serializers.push(fm.clone());
                        }
                    }
                    // Query-forwarding gate union: delegates receiving
                    // the same PromisedQueryPtr resolve the same
                    // documented string args inside their own bodies.
                    for gf in gfs {
                        if !m.gate_fields.contains(gf) {
                            m.gate_fields.push(gf.clone());
                        }
                    }
                    for cf in cfs {
                        if !m.converted_fields.contains(cf) {
                            m.converted_fields.push(cf.clone());
                        }
                    }
                    for pc in pcs {
                        if !m.primary_constructions.iter().any(|e| e.ctor == pc.ctor && e.line == pc.line && e.sig == pc.sig) {
                            let mut npc = pc.clone();
                            npc.direct = false;
                            npc.origin = callee.clone();
                            m.primary_constructions.push(npc);
                        }
                    }
                    for de in des {
                        if !m.dispatch_edges
                            .iter()
                            .any(|e| e.ctor == de.ctor && e.line == de.line && e.callback == de.callback)
                        {
                            let mut nde = de.clone();
                            nde.origin = callee.clone();
                            m.dispatch_edges.push(nde);
                        }
                    }
                    for cs in css {
                        if !m.call_sigs.contains(cs) {
                            m.call_sigs.push(cs.clone());
                        }
                    }
                    for fm in fms {
                        if !m.full_mode_serializers.contains(fm) {
                            m.full_mode_serializers.push(fm.clone());
                        }
                    }
                    for r in reqs {
                        if !m.request_types.contains(r) {
                            m.request_types.push(r.clone());
                        }
                    }
                    for ser in sers {
                        if !m.response_serializers.contains(ser) {
                            m.response_serializers.push(ser.clone());
                        }
                    }
                    for f in reads {
                        if seen_keys.insert(format!("{}|{}", f.field, via)) {
                            let mut nf = f.clone();
                            nf.via = via.clone();
                            downstream.push(nf);
                        }
                    }
                    for d in dels {
                        queue.push((d.clone(), format!("{via}->{d}")));
                    }
                }
            }
            m.downstream_arg_reads = downstream;
        }
        println!("downstream expansion done ({} delegate functions cached)", fn_cache.len());
    phase_log("downstream");
    }
    // Callback-class expansion (graph/BFS): TdOn*Callback
    // continuations construct Json* responses; callbacks chain
    // to further callbacks (e.g. getChat -> pinned-message
    // callback). Expand the reachable callback graph to a
    // fixpoint with memoization per class name.
    {
        let mut cb_facts: std::collections::HashMap<String, (Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<String>)> =
            std::collections::HashMap::new();
        let mut queue: std::collections::VecDeque<String> = std::collections::VecDeque::new();
        for m in &methods {
            for c in &m.callbacks {
                queue.push_back(c.clone());
            }
        }
        let mut rounds = 0usize;
        while let Some(cb) = queue.pop_front() {
            if cb_facts.contains_key(&cb) || rounds >= 500 {
                continue;
            }
            rounds += 1;
            let mut sers: Vec<String> = Vec::new();
            let mut reqs: Vec<String> = Vec::new();
            let mut outgoing: Vec<String> = Vec::new();
            let mut result_types: Vec<String> = Vec::new();
            let mut answer_kinds: Vec<String> = Vec::new();
            let mut full_modes: Vec<String> = Vec::new();
            for filter in [format!("Client::{cb}"), cb.clone()] {
                match ctx.dump(&filter) {
                    Ok(objs) => {
                        let f = handler_facts_from_objs(&objs, &helper_kind, &consts, &|v| ctx.line_at(v));
                        sers = f.response_serializers;
                        reqs = f.request_types;
                        outgoing = f.callbacks;
                        result_types = f.callback_result_types;
                        answer_kinds = f.answer_kinds;
                        full_modes = f.full_mode_serializers;
                        // Expand return_* answer helpers called from
                        // callback bodies (return_gifts,
                        // return_received_gifts, return_chat_full_info,
                        // ...): they construct the final Json* answer
                        // one hop below the callback.
                        let mut ret_callees: BTreeSet<String> = BTreeSet::new();
                        {
                            // Filtered dumps can prune nested lambda
                            // bodies (send_closure(&Client::return_*)
                            // inside on_result lambdas): also text-scan
                            // the class definition in Client.cpp.
                            let cpp_text = std::fs::read_to_string(&client_cpp).unwrap_or_default();
                            if let Some(pos) = cpp_text.find(&format!("class Client::{cb}")) {
                                let mut depth = 0i32;
                                let mut started = false;
                                let mut end = pos;
                                for (i, ch) in cpp_text[pos..].char_indices() {
                                    match ch {
                                        '{' => { depth += 1; started = true; }
                                        '}' => {
                                            depth -= 1;
                                            if started && depth == 0 {
                                                end = pos + i;
                                                break;
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                let seg = &cpp_text[pos..=end.min(cpp_text.len().saturating_sub(1))];
                                for tok in seg.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                                    if tok.starts_with("return_") && tok.len() > 7 {
                                        ret_callees.insert(tok.to_string());
                                    }
                                }
                            }
                            let arr = Value::Array(objs.clone());
                            let mut sub_nodes = Vec::new();
                            walk(&arr, &mut sub_nodes);
                            for n in sub_nodes {
                                if let Some(cn) = callee_name(n) {
                                    if cn.starts_with("return_") {
                                        ret_callees.insert(cn);
                                    }
                                }
                                // Function-pointer references passed to
                                // send_closure: &Client::return_chat_full_info.
                                if kind(n) == "DeclRefExpr" {
                                    if let Some(rname) = decl_ref_name(n) {
                                        if rname.starts_with("return_") {
                                            ret_callees.insert(rname);
                                        }
                                    }
                                }
                            }
                        }
                        for rc in ret_callees {
                            if let Ok(robjs) = ctx.dump(&format!("Client::{rc}")) {
                                let rf = handler_facts_from_objs(&robjs, &helper_kind, &consts, &|v| ctx.line_at(v));
                                for x in rf.response_serializers {
                                    if !sers.contains(&x) {
                                        sers.push(x);
                                    }
                                }
                                for x in rf.answer_kinds {
                                    if !answer_kinds.contains(&x) {
                                        answer_kinds.push(x);
                                    }
                                }
                                for x in rf.callback_result_types {
                                    if !result_types.contains(&x) {
                                        result_types.push(x);
                                    }
                                }
                                for x in rf.full_mode_serializers {
                                    if !full_modes.contains(&x) {
                                        full_modes.push(x);
                                    }
                                }
                            }
                        }
                        break;
                    }
                    Err(e) => diagnostics.push(format!("callback {cb} filter {filter}: {e}")),
                }
            }
            for o in &outgoing {
                if !cb_facts.contains_key(o) {
                    queue.push_back(o.clone());
                }
            }
            cb_facts.insert(cb, (sers, reqs, outgoing, result_types, answer_kinds, full_modes));
        }
        if !queue.is_empty() {
            diagnostics.push(format!(
                "{}: {} classes not expanded", CALLBACK_BUDGET_MSG,
                queue.len()
            ));
        }
        for m in &mut methods {
            let mut visited: BTreeSet<String> = BTreeSet::new();
            let mut stack: Vec<String> = m.callbacks.clone();
            while let Some(cb) = stack.pop() {
                if !visited.insert(cb.clone()) {
                    continue;
                }
                if let Some((sers, reqs, outgoing, rts, aks, fms)) = cb_facts.get(&cb) {
                    for ak in aks {
                        if !m.answer_kinds.contains(ak) {
                            m.answer_kinds.push(ak.clone());
                        }
                    }
                    for fm in fms {
                        if !m.full_mode_serializers.contains(fm) {
                            m.full_mode_serializers.push(fm.clone());
                        }
                    }
                    for r in rts {
                        if !m.callback_result_types.contains(r) {
                            m.callback_result_types.push(r.clone());
                        }
                    }
                    for ser in sers {
                        if !m.response_serializers.contains(ser) {
                            m.response_serializers.push(ser.clone());
                        }
                    }
                    for r in reqs {
                        if !m.request_types.contains(r) {
                            m.request_types.push(r.clone());
                        }
                    }
                    for o in outgoing {
                        stack.push(o.clone());
                    }
                }
            }
        }
        println!("callback expansion done ({} callback classes)", cb_facts.len());
    phase_log("callbacks");
    }
    // Method-name-dispatched answers (TDLib update flow): functions
    // branching on query->method() string comparisons and calling
    // answer_query attribute Json* serializers per method name
    // (e.g. on_message_send_succeeded answers JsonMessageId for
    // copymessage and encodes JsonMessageId elements for
    // forwardmessages/copymessages, Client.cpp:14261-14282).
    {
        let text = std::fs::read_to_string(&client_cpp).unwrap_or_default();
        let dispatch_fns = dispatch_answer_functions(&text);
        for f in &dispatch_fns {
            match ctx.dump(&format!("Client::{f}")) {
                Ok(objs) => {
                    let attributed = dispatch_answers_from_objs(&objs);
                    for (mname, sers) in &attributed {
                        for m in &mut methods {
                            if &m.registered_name == mname {
                                for ser in sers {
                                    if !m.response_serializers.contains(ser) {
                                        m.response_serializers.push(ser.clone());
                                    }
                                }
                            }
                        }
                    }
                    println!("dispatch answers from {f}: {:?}", attributed.keys().collect::<Vec<_>>());
                }
                Err(e) => diagnostics.push(format!("dispatch function {f}: dump failed: {e}")),
            }
        }
    }
    methods.sort_by(|a, b| a.registered_name.cmp(&b.registered_name));
    let total_args: usize = methods.iter().map(|m| m.arg_reads.len()).sum();
    println!("methods emitted: {}, arg facts: {}", methods.len(), total_args);
    phase_log("methods-emitted");

    let mut serializers: Vec<SerializerFact> = Vec::new();
    if stage == "all" && only.is_none() {
        let classes = serializer_classes(&client_h, &client_cpp);
        println!("serializer classes: {}", classes.len());
        let results = parallel_map(classes, extractor_workers(), |class| {
            let (fields, found, kind, diags) = serializer_fields(&ctx, class);
            (class.clone(), fields, found, kind, diags)
        });
        for (class, fields, found, kind, diags) in results {
            diagnostics.extend(diags);
            if found {
                serializers.push(SerializerFact { class, store_kind: kind, fields });
            }
        }
        serializers.sort_by(|a, b| a.class.cmp(&b.class));
        println!("serializers with fields: {}", serializers.len());
    phase_log("serializers");
    }

    // Bounded TDLib-side validation provenance (chat-member
    // ban class): attach recorded rejects to methods whose
    // primary TL constructor is in the traced class.
    {
        let facts = td_validation_facts(&server);
        let by_ctor: std::collections::HashMap<&str, &TdValidationFact> =
            facts.iter().map(|f| (f.tl_ctor.as_str(), f)).collect();
        for m in &mut methods {
            let mut attached: Vec<&std::string::String> = Vec::new();
            for ct in &m.primary_request_types {
                if by_ctor.contains_key(ct.as_str()) && !attached.contains(&ct) {
                    attached.push(ct);
                }
            }
            for c in &m.primary_constructions {
                if by_ctor.contains_key(c.ctor.as_str()) && !attached.iter().any(|x| *x == &c.ctor) {
                    attached.push(&c.ctor);
                }
            }
            for ct in attached {
                if let Some(f) = by_ctor.get(ct.as_str()) {
                    m.tdlib_validation.push((*f).clone());
                }
            }
        }
        println!("td validation classes traced: {}", facts.len());
    }

    // Positive completeness attestation: downstream fixpoint
    // and callback BFS both closed within budget, pins verified.
    // Absence of this block in a consumed IR means assertions
    // based on absence of evidence must not be made.
    let downstream_closed = !diagnostics.iter().any(|d| d.contains(DOWNSTREAM_BUDGET_MSG));
    let callback_closed = !diagnostics.iter().any(|d| d.contains(CALLBACK_BUDGET_MSG));
    let pins_verified = server_head == SERVER_COMMIT && td_head == TD_COMMIT;
    let mut source = BTreeMap::new();
    source.insert(
        "analysis_attestation".into(),
        serde_json::json!({
            "downstream_fixpoint": if downstream_closed { "closed" } else { "budget_exhausted" },
            "callback_bfs": if callback_closed { "closed" } else { "budget_exhausted" },
            "pins_verified": pins_verified,
        })
        .to_string(),
    );
    source.insert("server_commit".into(), server_head);
    source.insert("td_commit".into(), td_head);
    source.insert("extractor".into(), "tba-cpp-extractor (Rust, Clang AST JSON dumps)".into());
    source.insert("client_cpp".into(), "telegram-bot-api/Client.cpp".into());

    let tl_path = server.join("td/td/generate/scheme/td_api.tl");
    let tl_constructors = tl_constructors(&tl_path);
    println!("tl constructors: {}", tl_constructors.len());
    phase_log("tl");
    let ir = ObservedIr {
        source,
        consts: consts.clone(),
        helpers: helpers_list,
        methods,
        serializers,
        tl_constructors,
        diagnostics,
    };
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    std::fs::write(&out_path, serde_json::to_string_pretty(&ir).unwrap()).expect("write observed IR");
    println!("wrote {}", out_path.display());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn declref(name: &str) -> Value {
        json!({"kind": "DeclRefExpr", "referencedDecl": {"name": name}})
    }
    fn strlit(s: &str) -> Value {
        json!({"kind": "StringLiteral", "value": format!("\"{s}\"")})
    }
    fn intlit(s: &str) -> Value {
        json!({"kind": "IntegerLiteral", "value": s})
    }
    fn call(callee: &str, args: Vec<Value>) -> Value {
        let mut inner = vec![declref(callee)];
        inner.extend(args);
        json!({"kind": "CallExpr", "inner": inner})
    }
    fn member_call(member: &str, args: Vec<Value>) -> Value {
        let mut inner = vec![json!({"kind": "MemberExpr", "name": member})];
        inner.extend(args);
        json!({"kind": "CXXMemberCallExpr", "inner": inner})
    }

    fn kind_of<'a>(facts: &'a [HelperFact], name: &str) -> &'a str {
        facts.iter().find(|f| f.name == name).map(|f| f.kind.as_str()).unwrap_or("missing")
    }

    #[test]
    fn inventory_from_synthetic_dump() {
        let emplace = |name: &str, handler: &str| {
            json!({"kind": "CXXMemberCallExpr", "inner": [
                declref("emplace"), strlit(name), declref(handler)
            ]})
        };
        let objs = vec![json!({"kind": "CXXMethodDecl", "name": "init_methods",
            "inner": [emplace("getme", "process_get_me_query"),
                      emplace("getchatmembercount", "process_get_chat_member_count_query"),
                      emplace("getchatmemberscount", "process_get_chat_member_count_query"),
                      emplace("getme", "process_other_query")]})];
        let pairs = inventory_from_objs(&objs, &|_| None);
        assert_eq!(pairs.len(), 3, "duplicate name must keep first registration");
        assert_eq!(pairs[0].0, "getchatmembercount");
        assert_eq!(pairs[2].1, "process_get_me_query");
    }

    fn handler_fixture(with_clamp: bool) -> Vec<Value> {
        let limit_call = if with_clamp {
            call("get_integer_arg", vec![declref("query"), strlit("limit"), intlit("100"), intlit("1"), intlit("50")])
        } else {
            declref("query")
        };
        let text_cond = member_call("has_arg", vec![strlit("text")]);
        let caption_call = call("get_required_string_arg", vec![declref("query"), strlit("caption")]);
        vec![json!({"kind": "CXXMethodDecl", "name": "process_fake_query", "inner": [
            {"kind": "CompoundStmt", "inner": [
                limit_call,
                {"kind": "IfStmt", "inner": [text_cond, caption_call]},
                {"kind": "CallExpr", "type": {"qualType": "object_ptr<td::td_api::sendMessage>"}, "inner": [declref("make_object")]},
                {"kind": "CXXTemporaryObjectExpr", "type": {"qualType": "telegram_bot_api::Client::JsonPhoto"}, "inner": []}
            ]}
        ]})]
    }

    #[test]
    fn handler_facts_from_synthetic_dump() {
        let helpers: HashMap<String, String> =
            HashMap::from([("get_integer_arg".into(), "clamp".into()), ("get_required_string_arg".into(), "reject-if-empty".into())]);
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let facts = handler_facts_from_objs(&handler_fixture(true), &helpers, &consts, &|_| None);
        let limit = facts.reads.iter().find(|f| f.field == "limit").expect("limit read");
        assert_eq!(limit.helper, "get_integer_arg");
        assert!(limit.args.iter().any(|a| a == "int:100"), "{:?}", limit.args);
        assert!(facts.request_types.contains(&"sendMessage".to_string()), "{:?}", facts.request_types);
        assert!(facts.delegates.iter().any(|d| d == "get_integer_arg"), "helper-read callsites register delegates for downstream expansion: {:?}", facts.delegates);
        assert!(facts.response_serializers.contains(&"JsonPhoto".to_string()), "{:?}", facts.response_serializers);
        assert_eq!(facts.dependencies.len(), 1, "{:?}", facts.dependencies.iter().map(|d| (d.condition_field.clone(), d.condition_kind.clone())).collect::<Vec<_>>());
        assert_eq!(facts.dependencies[0].condition_field, "text");
        assert!(facts.dependencies[0].conditioned_fields.contains(&"caption".to_string()));
        let mutant = handler_facts_from_objs(&handler_fixture(false), &helpers, &consts, &|_| None);
        assert!(mutant.reads.iter().all(|f| f.field != "limit"), "limit fact must depend on the clamp call");
    }

    #[test]
    fn dependencies_record_guard_polarity() {
        // Real Clang shapes: !has_arg(f) and arg(f).empty() guards.
        // Then-branch kinds must record the actual polarity: negated
        // guards condition on absence; arg().empty() detection looks
        // at the OUTER empty() call's receiver, not inside arg().
        let helpers: HashMap<String, String> = HashMap::from([
            ("get_integer_arg".to_string(), "clamp".to_string()),
            ("get_required_string_arg".to_string(), "reject-if-empty".to_string()),
        ]);
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let caption_call = || call("get_required_string_arg", vec![declref("query"), strlit("caption")]);
        let limit_call = || {
            call("get_integer_arg", vec![declref("query"), strlit("limit"), intlit("100"), intlit("1"), intlit("50")])
        };
        let neg = |inner: Value| json!({"kind": "UnaryOperator", "opcode": "!", "inner": [inner]});
        let arg_call = |field: &str| call("arg", vec![declref("query"), strlit(field)]);
        let empty_of = |field: &str| member_call("empty", vec![arg_call(field)]);
        let mk = |cond: Value| {
            vec![json!({"kind": "CXXMethodDecl", "name": "process_polarity_query", "inner": [
                {"kind": "CompoundStmt", "inner": [
                    {"kind": "IfStmt", "inner": [cond, caption_call(), limit_call()]}
                ]}
            ]})]
        };
        let kinds = |facts: &HandlerFacts| -> Vec<(String, String)> {
            facts
                .dependencies
                .iter()
                .map(|d| (d.condition_kind.clone(), d.conditioned_fields.join(",")))
                .collect()
        };
        // !has_arg("text"): then = absent, else = present.
        let f1 = handler_facts_from_objs(
            &mk(neg(member_call("has_arg", vec![strlit("text")]))),
            &helpers,
            &consts,
            &|_| None,
        );
        assert_eq!(
            kinds(&f1),
            vec![
                ("has_arg-negated".to_string(), "caption".to_string()),
                ("has_arg-negated-else".to_string(), "limit".to_string())
            ],
            "{:?}",
            kinds(&f1)
        );
        // arg("text").empty() (non-negated): then = absent.
        let f2 = handler_facts_from_objs(&mk(empty_of("text")), &helpers, &consts, &|_| None);
        assert_eq!(
            kinds(&f2),
            vec![
                ("arg-empty-check".to_string(), "caption".to_string()),
                ("arg-empty-check-else".to_string(), "limit".to_string())
            ],
            "{:?}",
            kinds(&f2)
        );
        // Real Clang shape for arg().empty(): receiver inside the
        // MemberExpr callee under cast/temporary wrappers.
        let real_empty = |negated: bool| {
            let core = json!({"kind": "CXXMemberCallExpr", "inner": [
                {"kind": "MemberExpr", "name": "empty", "inner": [
                    {"kind": "ImplicitCastExpr", "inner": [
                        {"kind": "MaterializeTemporaryExpr", "inner": [
                            {"kind": "CXXBindTemporaryExpr", "inner": [arg_call("text")]}
                        ]}
                    ]}
                ]}
            ]});
            if negated { neg(core) } else { core }
        };
        let f4 = handler_facts_from_objs(&mk(real_empty(false)), &helpers, &consts, &|_| None);
        assert_eq!(
            kinds(&f4),
            vec![
                ("arg-empty-check".to_string(), "caption".to_string()),
                ("arg-empty-check-else".to_string(), "limit".to_string())
            ],
            "real-shape arg().empty(): {:?}",
            kinds(&f4)
        );
        let f5 = handler_facts_from_objs(&mk(real_empty(true)), &helpers, &consts, &|_| None);
        assert_eq!(
            kinds(&f5),
            vec![
                ("arg-empty-check-negated".to_string(), "caption".to_string()),
                ("arg-empty-check-negated-else".to_string(), "limit".to_string())
            ],
            "real-shape !arg().empty(): {:?}",
            kinds(&f5)
        );
        // !arg("text").empty(): then = present.
        let f3 = handler_facts_from_objs(&mk(neg(empty_of("text"))), &helpers, &consts, &|_| None);
        assert_eq!(
            kinds(&f3),
            vec![
                ("arg-empty-check-negated".to_string(), "caption".to_string()),
                ("arg-empty-check-negated-else".to_string(), "limit".to_string())
            ],
            "{:?}",
            kinds(&f3)
        );
    }

    #[test]
    fn client_method_callees_register_as_delegates() {
        // Query-first Client:: callees outside helper/do_/
        // process_ prefixes (update_allowed_update_types)
        // register as delegates when in the client-method set.
        let helpers: HashMap<String, String> = HashMap::new();
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let objs = vec![json!({"kind": "CXXMethodDecl", "name": "process_x_query", "inner": [
            {"kind": "CompoundStmt", "inner": [
                call("update_allowed_update_types", vec![declref("query")]),
                call("some_td_function", vec![declref("query")])
            ]}
        ]})];
        let client_methods: BTreeSet<String> = ["update_allowed_update_types".to_string()].into_iter().collect();
        let facts = handler_facts_from_objs_cm(&objs, &helpers, &consts, &|_| None, &client_methods, true);
        assert!(facts.delegates.iter().any(|d| d == "update_allowed_update_types"), "{:?}", facts.delegates);
        assert!(!facts.delegates.iter().any(|d| d == "some_td_function"), "non-Client callees not registered: {:?}", facts.delegates);
        // Name scanner collects Client:: definition spellings.
        let names = scan_client_method_names("td::Status Client::process_get_updates_query(PromisedQueryPtr &q) { Client::TdOnOkCallback x; }");
        assert!(names.contains("process_get_updates_query"));
        assert!(!names.iter().any(|n| n.starts_with('T')), "nested class names excluded: {names:?}");
    }

    #[test]
    fn td_api_type_names_qualified_and_unqualified() {
        // Clang >= 19 spells td_api types fully qualified;
        // clang-18 (hosted ubuntu-24.04) spells the specimen
        // make_object return unqualified inside namespace td.
        assert_eq!(td_api_type_names("object_ptr<td::td_api::sendMessage>"), vec!["sendMessage".to_string()]);
        assert_eq!(td_api_type_names("object_ptr<sendMessage>"), vec!["sendMessage".to_string()]);
        assert_eq!(td_api_type_names("td::object_ptr<td::td_api::banChatMember>"), vec!["banChatMember".to_string()]);
        assert_eq!(td_api_type_names("td::Result<td::td_api::message>"), vec!["message".to_string()]);
        assert!(td_api_type_names("int64").is_empty());
        assert!(td_api_type_names("td::Slice").is_empty());
        assert_eq!(td_api_type_names("message"), vec!["message".to_string()]);
        // Nested wrappers must not leak the wrapper name
        // (review counterexamples).
        assert_eq!(td_api_type_names("object_ptr<vector<sendMessage>>"), vec!["sendMessage".to_string()]);
        assert_eq!(td_api_type_names("object_ptr<td::vector<object_ptr<sendMessage>>>"), vec!["sendMessage".to_string()]);
        assert_eq!(td_api_type_names("td::Result<td_api::object_ptr<td_api::RichText>>"), vec!["RichText".to_string()]);
        assert!(td_api_type_names("object_ptr<T>").is_empty());
        assert!(td_api_type_names("object_ptr<JsonValue>").is_empty());
        assert!(td_api_type_names("String").is_empty());
        assert!(td_api_type_names("td::Unit").is_empty());
        assert!(td_api_type_names("td::Promise<td::td_api::Object>").is_empty(), "qualified junk must not fall through to bare scan");
        assert!(td_api_type_names("xtd_api::Foo").is_empty(), "td_api:: inside a longer identifier is not a qualification");
        assert_eq!(td_api_type_names("object_ptr<xtd_api::Foo>"), Vec::<String>::new());
        assert_eq!(td_api_type_names("const sendMessage *&"), vec!["sendMessage".to_string()]);
        assert_eq!(td_api_type_names("object_ptr<sendMessage> ((lambda at /tmp/x/y/Client.cpp:1:1) &&)"), vec!["sendMessage".to_string()]);
        assert!(td_api_type_names("void (Promise<td::Unit> &&)").is_empty());
        assert_eq!(td_api_type_names("const array<object_ptr<message>>"), vec!["message".to_string()]);
    }

    #[test]
    fn is_query_type_is_token_aware() {
        assert!(is_query_type("const Query *"));
        assert!(is_query_type("telegram_bot_api::Query *"));
        assert!(is_query_type("PromisedQueryPtr &"));
        assert!(is_query_type("td::Promise<telegram_bot_api::Query> &"));
        assert!(!is_query_type("td::vector<object_ptr<td_api::InputInlineQueryResult>>"));
        assert!(!is_query_type("int64"));
        assert!(!is_query_type(""));
        assert!(!is_query_type("PromisedQueryPtrFoo &"), "prefix lookalikes are not Query types");
        assert!(!is_query_type("MyQuery &"), "substring inside a longer identifier is not Query");
    }

    #[test]
    fn eval_int_expr_preserves_cpp_integer_semantics() {
        // Minimized counterexamples from the extraction audit: C++ octal
        // literals must not be read as decimal, suffixed/binary/separated
        // literals must not be silently omitted, and overflowing/shift-
        // invalid expressions must fail closed (None), never panic/wrap.
        let mut consts: BTreeMap<String, i64> = BTreeMap::new();
        consts.insert("BASE".to_string(), 100);
        consts.insert("NEG".to_string(), -5);
        assert_eq!(eval_int_expr("0777", &consts, 0), Some(511), "octal 0777");
        assert_eq!(eval_int_expr("08", &consts, 0), None, "invalid octal");
        assert_eq!(eval_int_expr("0b1010", &consts, 0), Some(10), "binary");
        assert_eq!(eval_int_expr("100LL", &consts, 0), Some(100), "LL suffix");
        assert_eq!(eval_int_expr("0xFFu", &consts, 0), None, "unsigned suffix fails closed (signed evaluator)");
        assert_eq!(eval_int_expr("-1u", &consts, 0), None, "negated unsigned literal must not wrap to -1");
        assert_eq!(eval_int_expr("1u - 2", &consts, 0), None, "unsigned arithmetic must not wrap to -1");
        assert_eq!(eval_int_expr("42UU", &consts, 0), None, "invalid suffix grammar");
        assert_eq!(eval_int_expr("42LLL", &consts, 0), None, "invalid suffix grammar");
        assert_eq!(eval_int_expr("1'000'000", &consts, 0), Some(1_000_000), "digit separators");
        assert_eq!(eval_int_expr("BASE + 0777", &consts, 0), Some(611), "const + octal");
        assert_eq!(eval_int_expr("-NEG", &consts, 0), Some(5), "unary minus const ref");
        assert_eq!(eval_int_expr("5--3", &consts, 0), Some(8), "binary minus unary minus");
        assert_eq!(eval_int_expr("(int64_t)42", &consts, 0), Some(42), "simple cast");
        assert_eq!(eval_int_expr("(uint8_t)300", &consts, 0), None, "narrowing cast must not discard type");
        assert_eq!(eval_int_expr("(bool)42", &consts, 0), None, "bool cast fails closed");
        assert_eq!(eval_int_expr("(double)7 / 2", &consts, 0), None, "floating cast fails closed");
        assert_eq!(eval_int_expr("(int32_t)2147483648LL", &consts, 0), None, "int32 cast range check");
        assert_eq!(eval_int_expr("(int)42", &consts, 0), Some(42), "int32 cast in range");
        assert_eq!(eval_int_expr("1 << 62", &consts, 0), Some(1i64 << 62), "valid shift");
        assert_eq!(eval_int_expr("1 << 64", &consts, 0), None, "shift overflow fails closed");
        assert_eq!(eval_int_expr("2 << 62", &consts, 0), None, "left-shift value overflow fails closed");
        assert_eq!(eval_int_expr("1 << 63", &consts, 0), None, "left-shift into sign bit fails closed");
        assert_eq!(eval_int_expr("(long)(1 + 2)", &consts, 0), Some(3), "cast of parenthesized");
        assert_eq!(eval_int_expr("(int64_t)(42)", &consts, 0), Some(42), "cast of parenthesized atom");
        assert_eq!(eval_int_expr("100'", &consts, 0), None, "trailing digit separator invalid");
        assert_eq!(eval_int_expr("1''000", &consts, 0), None, "doubled digit separator invalid");
        assert_eq!(eval_int_expr("100'u", &consts, 0), None, "separator before suffix invalid");
        assert_eq!(eval_int_expr("0xFF'FF", &consts, 0), Some(65535), "hex digit separators");
        assert_eq!(eval_int_expr("0 << 64", &consts, 0), None, "shift amount >=64 invalid even for zero");
        assert_eq!(eval_int_expr("9223372036854775807 + 1", &consts, 0), None, "add overflow fails closed");
        assert_eq!(eval_int_expr("10 / 0", &consts, 0), None, "division by zero fails closed");
        assert_eq!(
            eval_int_expr("-9223372036854775808", &consts, 0),
            Some(i64::MIN),
            "i64::MIN literal"
        );
    }

    #[test]
    fn const_table_ignores_comments_and_assignments() {
        // Minimized counterexamples: commented-out constants and ordinary
        // assignments must never be minted into the const table, while
        // real static constexpr and explicit enum entries must resolve
        // with C++ semantics (implicit enumerators stay symbolic).
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-tmp")
            .join(format!("consttable-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let client_h = root.join("Client.h");
        let client_cpp = root.join("Client.cpp");
        std::fs::write(
            &client_h,
            r#"
            // static constexpr int32_t LINE_FAKE = 0777;
            /* static constexpr int32_t BLOCK_FAKE = 0777;
               enum Fake { FAKE_ENUM = 5 }; */
            static constexpr int32_t REAL_OCTAL = 0777;
            static constexpr int32_t REAL_EXPR = REAL_OCTAL + 1;
            enum class Mode : int {
              MODE_A = 10,
              MODE_B,
              MODE_C = MODE_A + 5,
              MODE_D
            };
            enum Single { SINGLE_A = 3, SINGLE_B };
            enum class Opaque : int;
            enum Delayed
            { DELAYED_A = 7 };
            enum E2 {
              BRACE_OPEN = '{',
              BRACE_B = 2
            };
            LEAK_FAKE = 777;
            static constexpr int32_t SEP = 1'000; /*
            static constexpr int32_t SEP_FAKE = 1;
            */
            static constexpr int32_t SEP_AFTER = 2;
            static constexpr const char *NOTE = "/* not a comment */";
            static constexpr int32_t AFTER_STRING = 42;
            enum Mode2 { MODE_X = 1 };
            enum Mode2 get_mode() {
              RET_ASSIGN = 55;
              return MODE_X;
            }
            static constexpr const char *RAW3 = R"(
            static constexpr int32_t RAW_FAKE = 13;
            )";
            static constexpr int32_t RAW_AFTER = 5;
            // static constexpr int32_t CONT_FAKE = 1; \
            static constexpr int32_t CONT_FAKE2 = 2;
            "#,
        )
        .unwrap();
        std::fs::write(
            &client_cpp,
            r#"
            void f() {
              SOME_VAR = 123;
              UPPER_ASSIGN = 0777;
              OPAQUE_FAKE = 99;
              STALE_FAKE = 55;
            }
            enum InCpp { CPP_ENUM = 7, CPP_NEXT };
            static constexpr int32_t CPP_REAL = 9;
            "#,
        )
        .unwrap();
        let consts = const_table(&client_h, &client_cpp);
        for fake in [
            "LINE_FAKE", "BLOCK_FAKE", "FAKE_ENUM", "SOME_VAR", "UPPER_ASSIGN",
            "OPAQUE_FAKE", "STALE_FAKE", "LEAK_FAKE", "SEP_FAKE", "BRACE_OPEN",
            "RET_ASSIGN", "RAW_FAKE", "CONT_FAKE", "CONT_FAKE2",
        ] {
            assert!(!consts.contains_key(fake), "{fake} must not be minted: {consts:?}");
        }
        assert_eq!(consts.get("REAL_OCTAL"), Some(&511));
        assert_eq!(consts.get("REAL_EXPR"), Some(&512));
        assert_eq!(consts.get("MODE_A"), Some(&10));
        assert_eq!(consts.get("MODE_C"), Some(&15), "explicit enum referencing earlier const");
        assert_eq!(consts.get("SINGLE_A"), Some(&3));
        assert_eq!(consts.get("CPP_ENUM"), Some(&7));
        // Implicit enumerators stay symbolic (historical domain): they
        // must not be minted with invented sequence values in this slice.
        for implicit in ["MODE_B", "MODE_D", "SINGLE_B", "CPP_NEXT"] {
            assert!(!consts.contains_key(implicit), "{implicit} implicit entry must stay symbolic");
        }
        assert_eq!(consts.get("CPP_REAL"), Some(&9));
        assert_eq!(consts.get("AFTER_STRING"), Some(&42), "string literal must not start a comment");
        assert_eq!(consts.get("DELAYED_A"), Some(&7), "split-header enum entry");
        assert_eq!(consts.get("BRACE_B"), Some(&2), "enum survives brace char literal");
        assert_eq!(consts.get("SEP"), Some(&1000), "digit separator is not a char literal");
        assert_eq!(consts.get("SEP_AFTER"), Some(&2), "block comment after separator still stripped");
        assert_eq!(consts.get("MODE_X"), Some(&1), "real enum before function definition");
        assert_eq!(consts.get("RAW_AFTER"), Some(&5), "raw string interior is not code");
        // CRLF-spliced // comment: continuation line stays commented.
        let stripped = strip_cpp_comments("// fake \\\r\nCRLF_FAKE = 1;\nKEEP = 2;");
        assert!(!stripped.contains("CRLF_FAKE"), "CRLF splice must continue comment: {stripped:?}");
        assert!(stripped.contains("KEEP = 2"), "line after CRLF splice is code: {stripped:?}");
    }

    #[test]
    fn numeric_limits_bound_requires_integral_nullary_call() {
        // Width binding: only a pure nullary numeric_limits<T>::min/max
        // call with an integral return type becomes an unbounded bound,
        // and the return type is preserved. Variables named min/max,
        // floating-point limits, and composite/non-nullary calls stay
        // symbolic instead of being over-claimed as unbounded.
        let nl_call = |ret: &str, fname: &str| {
            json!({"kind": "CallExpr", "inner": [
                {"kind": "ImplicitCastExpr", "inner": [
                    {"kind": "DeclRefExpr", "referencedDecl": {"name": fname},
                     "type": {"qualType": format!("{ret} () noexcept")}}
                ]}
            ]})
        };
        let wrap = |v: Value| json!({"kind": "ImplicitCastExpr", "inner": [v]});
        let typed_var = |name: &str, qt: &str| {
            json!({"kind": "DeclRefExpr", "referencedDecl": {"name": name}, "type": {"qualType": qt}})
        };
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let outer = call(
            "get_integer_arg",
            vec![
                typed_var("q", "const Query *"),
                wrap(nl_call("int", "min")),
                wrap(typed_var("min", "int32_t")),
                wrap(nl_call("double", "min")),
                nl_call("long", "max"),
                json!({"kind": "CallExpr", "inner": [
                    {"kind": "DeclRefExpr", "referencedDecl": {"name": "min"},
                     "type": {"qualType": "int (int) noexcept"}},
                    {"kind": "IntegerLiteral", "value": "1"}
                ]}),
            ],
        );
        let args = call_args(&outer, &consts);
        assert_eq!(args[0], "ref:q");
        assert_eq!(args[1], "unbounded-min:int", "integral numeric_limits::min binds width");
        assert_eq!(args[2], "ref:min", "local variable named min is not a numeric_limits bound");
        assert_eq!(args[3], "ref:min", "floating numeric_limits::min is not unbounded");
        assert_eq!(args[4], "unbounded-max:long", "integral numeric_limits::max binds width");
        assert!(!args[5].starts_with("unbounded"), "non-nullary min call stays symbolic: {}", args[5]);
        // lowest() integral maps like min; floating max() and composite
        // expressions stay symbolic.
        let outer2 = call(
            "get_integer_arg",
            vec![
                typed_var("q", "const Query *"),
                wrap(nl_call("int", "lowest")),
                json!({"kind": "BinaryOperator", "inner": [nl_call("int", "min"), intlit("1")]}),
                wrap(nl_call("double", "max")),
            ],
        );
        let args2 = call_args(&outer2, &consts);
        assert_eq!(args2[1], "unbounded-min:int", "integral lowest() binds like min");
        assert!(!args2[2].starts_with("unbounded"), "composite min()+1 stays symbolic: {}", args2[2]);
        assert_eq!(args2[3], "ref:max", "floating max() is not unbounded");
    }

    #[test]
    fn first_param_family_is_token_aware() {
        assert_eq!(first_param_family("const Query *"), "query");
        assert_eq!(first_param_family("td::JsonValue &&"), "jsonvalue");
        assert_eq!(first_param_family("td::JsonObject"), "jsonobject");
        assert_eq!(first_param_family("td::Slice"), "slice");
        assert_eq!(first_param_family("MyJsonValueWrapper"), "other", "substring must not claim jsonvalue family");
        assert_eq!(first_param_family("ByteSliceParser"), "other", "substring must not claim slice family");
        assert_eq!(first_param_family("int64"), "other");
    }

    #[test]
    fn classify_slice_and_mutable_slice_overloads_split_by_token_family() {
        // Classify and resolver share first_param_family: a Slice
        // overload keeps the slice family, a MutableSlice overload
        // must not claim it by substring.
        let parm = |ty: &str| {
            json!({"kind": "ParmVarDecl", "name": "v", "type": {"qualType": ty}})
        };
        let decl_slice = json!({"kind": "CXXMethodDecl", "name": "get_thing_ms", "inner": [
            parm("td::Slice"),
            {"kind": "CompoundStmt", "inner": [
                json!({"kind": "MemberExpr", "name": "empty", "inner": []}),
                call("Error", vec![intlit("400")])
            ]}
        ]});
        let decl_ms = json!({"kind": "CXXMethodDecl", "name": "get_thing_ms", "inner": [
            parm("td::MutableSlice"),
            {"kind": "CompoundStmt", "inner": [call("clamp", vec![declref("value")])]}
        ]});
        let facts = classify_from_objs(&[decl_slice, decl_ms], "get_thing_ms");
        let names: Vec<&str> = facts.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(kind_of(&facts, "get_thing_ms/1:slice"), "reject-if-empty", "{names:?}");
        assert_eq!(kind_of(&facts, "get_thing_ms/1:other"), "clamp", "{names:?}");
    }

    #[test]
    fn first_arg_query_test_uses_type_not_substring() {
        // Registration of Query-first Client callees keys on
        // the first argument's qualType, not on its rendered
        // name: callback_query_id (int64) must not register
        // send_request-style callees, while a renamed Query*
        // parameter (named "qq") must.
        let helpers: HashMap<String, String> = HashMap::new();
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let typed = |name: &str, qt: &str| {
            json!({"kind": "DeclRefExpr", "referencedDecl": {"name": name}, "type": {"qualType": qt}})
        };
        let objs = vec![json!({"kind": "CXXMethodDecl", "name": "process_x_query", "inner": [
            {"kind": "CompoundStmt", "inner": [
                call("send_request", vec![typed("callback_query_id", "int64"), typed("qq", "const Query *")]),
                call("update_allowed_update_types", vec![typed("qq", "const Query *")]),
                call("update_allowed_update_types", vec![typed("callback_query_id", "int64")]),
                // Request construction merely referencing the
                // query variable deeper in the subtree must not
                // register send_request (v2 subtree-search bug):
                call("send_request", vec![call("make_object", vec![typed("qq", "const Query *")])])
            ]}
        ]})];
        let client_methods: BTreeSet<String> =
            ["send_request".to_string(), "update_allowed_update_types".to_string()].into_iter().collect();
        let facts = handler_facts_from_objs_cm(&objs, &helpers, &consts, &|_| None, &client_methods, true);
        assert!(facts.delegates.iter().any(|d| d == "update_allowed_update_types"), "Query*-typed arg registers: {:?}", facts.delegates);
        assert!(!facts.delegates.iter().any(|d| d == "send_request"), "int64 arg mentioning query must not register: {:?}", facts.delegates);
    }

    #[test]
    fn td_validation_scanner_extracts_set_error_rejects() {
        // Bounded tdlib validation scan: explicit
        // promise.set_error(code, "message") rejects inside
        // the two traced DialogParticipantManager bodies are
        // recorded with lines; other functions are ignored.
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-tmp")
            .join(format!("tdval-{}", std::process::id()));
        let tele = root.join("td/td/telegram");
        std::fs::create_dir_all(&tele).unwrap();
        let needle = concat!("promise.set", "_error(");
        std::fs::write(
            tele.join("DialogParticipantManager.cpp"),
            format!(
                "void DialogParticipantManager::ban_dialog_participant( /*x*/ ) {{\n  if (!have) {{\n    return {needle}400, \"Chat not found\");\n  }}\n  switch (x) {{\n    case 1: return {needle}403, \"Private\");\n  }}\n}}\nvoid DialogParticipantManager::set_dialog_participant_status( /*x*/ ) {{\n  return {needle}400, \"Chat member status can't be changed in private chats\");\n}}\nvoid DialogParticipantManager::set_channel_participant_status( /*x*/ ) {{\n  if (!have_channel) {{\n    return {needle}400, \"Chat info not found\");\n  }}\n  return {needle}other_error);\n}}\nvoid DialogParticipantManager::set_channel_participant_status_impl( /*x*/ ) {{\n  return {needle}400, \"Can't promote self\");\n}}\nvoid DialogParticipantManager::restrict_channel_participant( /*x*/ ) {{\n  return {needle}\n        400, \"Can't restrict self\");\n}}\nclass EditChannelAdminQuery final : public Td::ResultHandler {{\n public:\n  void send(int x) {{\n    return promise_.set_error(400, \"nested dispatch reject\");\n  }}\n  void on_error(int st) {{\n    promise_.set_error(st);\n  }}\n}};\nclass EditChannelBannedQuery final : public Td::ResultHandler {{\n public:\n  void send(int x) {{\n    CHECK(x);\n  }}\n}};\nvoid Other::untraced() {{\n  return {needle}500, \"ignored\");\n}}\n"
            ),
        )
        .unwrap();
        std::fs::write(
            tele.join("MessagesManager.cpp"),
            "Result<td_api::object_ptr<td_api::message>> MessagesManager::send_message(DialogId dialog_id) {\n  if (content.empty()) {\n    return Status::Error(400, \"Can't send message without content\");\n  }\n  if (!have_dialog) {\n    return Status::Error(400, \"Chat not found\");\n  }\n  return send_closure_result(other_error);\n}\nResult<td_api::object_ptr<td_api::messages>> MessagesManager::send_message_group(DialogId dialog_id) {\n  return Status::Error(400, \"There are no messages to send\");\n}\nvoid MessagesManager::edit_message_text(MessageFullId mid) {\n  if (m == nullptr) {\n    return promise.set_error(400, \"Message not found\");\n  }\n  return promise.set_error(400, \"Message can't be edited\");\n}\nvoid MessagesManager::delete_messages(DialogId dialog_id) {\n  if (!message_id.is_valid()) {\n    return promise.set_error(400, \"Invalid message identifier\");\n  }\n}\nResult<td_api::object_ptr<td_api::messages>> MessagesManager::forward_messages(DialogId to_id) {\n  if (message_ids.empty()) {\n    return Status::Error(400, \"There are no messages to forward\");\n  }\n}\nvoid MessagesManager::pin_dialog_message(DialogId dialog_id) {\n  if (only_for_self) {\n    return promise.set_error(400, \"Messages can't be pinned only for self in the chat\");\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("ForumTopicManager.cpp"),
            "void ForumTopicManager::create_forum_topic(DialogId dialog_id) {\n  if (!can_create_topics) {\n    return promise.set_error(400, \"Not enough rights to create a topic\");\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("DialogManager.cpp"),
            "void DialogManager::set_dialog_title(DialogId dialog_id) {\n  if (!have_dialog) {\n    return promise.set_error(400, \"Chat not found\");\n  }\n  return promise.set_error(400, \"Title must be non-empty\");\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("DialogInviteLinkManager.cpp"),
            "void DialogInviteLinkManager::export_dialog_invite_link(DialogId dialog_id) {\n  if (creates_join_request && usage_limit > 0) {\n    return promise.set_error(400, \"Member limit can't be specified for links requiring administrator approval\");\n  }\n}\nvoid DialogInviteLinkManager::export_dialog_invite_link_impl(DialogId dialog_id) {\n  TRY_STATUS_PROMISE(promise, can_manage_dialog_invite_links(dialog_id));\n}\nvoid DialogInviteLinkManager::edit_dialog_invite_link(DialogId dialog_id) {\n  if (invite_link.empty()) {\n    return promise.set_error(400, \"Invite link must be non-empty\");\n  }\n}\nvoid DialogInviteLinkManager::revoke_dialog_invite_link(DialogId dialog_id) {\n  if (invite_link.empty()) {\n    return promise.set_error(400, \"Invite link must be non-empty\");\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("CallbackQueriesManager.cpp"),
            "void CallbackQueriesManager::answer_callback_query(int64 callback_query_id) {\n  td_->create_handler<SetBotCallbackAnswerQuery>(std::move(promise))\n      ->send(callback_query_id);\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("Payments.cpp"),
            "void answer_shipping_query(Td *td, int64 shipping_query_id) {\n  if (options.empty()) {\n    return promise.set_error(400, \"There must be at least one shipping option\");\n  }\n}\nvoid answer_pre_checkout_query(Td *td, int64 pre_checkout_query_id) {\n  td->create_handler<SetBotPreCheckoutAnswerQuery>(std::move(promise))->send(pre_checkout_query_id);\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("StoryManager.cpp"),
            "void StoryManager::send_story(DialogId dialog_id) {\n  if (!have_dialog) {\n    return promise.set_error(400, \"Chat not found\");\n  }\n}\nvoid StoryManager::edit_business_story(DialogId owner_dialog_id, StoryId story_id) {\n  if (!can_edit) {\n    return promise.set_error(400, \"Story can't be edited\");\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("BusinessConnectionManager.cpp"),
            "void BusinessConnectionManager::delete_business_story(BusinessConnectionId business_connection_id, StoryId story_id) {\n  TRY_STATUS_PROMISE(promise, check_business_connection(business_connection_id));\n}\nvoid BusinessConnectionManager::set_business_name(BusinessConnectionId business_connection_id) {\n  TRY_STATUS_PROMISE(promise, check_business_connection(business_connection_id));\n}\nvoid BusinessConnectionManager::transfer_business_stars(BusinessConnectionId business_connection_id, int64 star_count) {\n  if (star_count <= 0) {\n    return promise.set_error(400, \"Invalid amount of Telegram Stars to transfer specified\");\n  }\n}\nvoid BusinessConnectionManager::read_business_message(BusinessConnectionId business_connection_id, DialogId dialog_id) {\n  TRY_STATUS_PROMISE(promise, check_business_connection(business_connection_id));\n}\nvoid BusinessConnectionManager::delete_business_messages(BusinessConnectionId business_connection_id) {\n  if (message_ids.size() > 100) {\n    return promise.set_error(400, \"Too many messages identifiers specified\");\n  }\n}\nvoid BusinessConnectionManager::set_business_about(BusinessConnectionId business_connection_id) {\n  TRY_STATUS_PROMISE(promise, check_business_connection(business_connection_id));\n}\nvoid BusinessConnectionManager::set_business_username(BusinessConnectionId business_connection_id) {\n  if (!username.empty() && !is_allowed_username(username)) {\n    return promise.set_error(400, \"Username is invalid\");\n  }\n}\nvoid BusinessConnectionManager::set_business_gift_settings(BusinessConnectionId business_connection_id) {\n  TRY_STATUS_PROMISE(promise, check_business_connection(business_connection_id));\n}\nvoid BusinessConnectionManager::get_business_star_status(BusinessConnectionId business_connection_id) {\n  TRY_STATUS_PROMISE(promise, check_business_connection(business_connection_id));\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("StarGiftManager.cpp"),
            "void StarGiftManager::send_gift(int64 gift_id, DialogId dialog_id) {\n  if (it == gift_prices_.end()) {\n    return promise.set_error(400, \"Gift not found\");\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("StarManager.cpp"),
            "void StarManager::refund_star_payment(UserId user_id) {\n  TRY_RESULT_PROMISE(promise, input_user, td_->user_manager_->get_input_user(user_id));\n}\nvoid StarManager::edit_user_star_subscription(UserId user_id) {\n  TRY_RESULT_PROMISE(promise, input_user, td_->user_manager_->get_input_user(user_id));\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("Premium.cpp"),
            "void gift_premium_with_stars(Td *td, UserId user_id, int64 star_count) {\n  TRY_STATUS_PROMISE(promise, check_payment_amount(currency, star_count));\n}\nStatus check_payment_amount(string &currency, int64 amount) {\n  if (amount <= 0) {\n    return Status::Error(400, \"Invalid amount of the currency specified\");\n  }\n  return Status::OK();\n}\n",
        )
        .unwrap();
        std::fs::write(
            tele.join("Requests.cpp"),
            "void Requests::on_request(uint64 id, const td_api::banChatMember &request) {}\nvoid Requests::on_request(uint64 id, td_api::setChatMemberStatus &request) {}\n",
        )
        .unwrap();
        let facts = td_validation_facts(&root);
        assert_eq!(facts.len(), 36, "{facts:?}");
        let ban = facts.iter().find(|f| f.tl_ctor == "banChatMember").expect("ban class");
        assert_eq!(ban.td_function, "DialogParticipantManager::ban_dialog_participant");
        assert_eq!(ban.requests_line, Some(1));
        assert_eq!(ban.rejects.len(), 2, "{:?}", ban.rejects);
        assert_eq!(ban.rejects[0].code, Some(400));
        assert_eq!(ban.rejects[0].message, "Chat not found");
        assert_eq!(ban.rejects[0].line, 3);
        assert_eq!(ban.rejects[1].message, "Private");
        let set = facts.iter().find(|f| f.tl_ctor == "setChatMemberStatus").expect("set class");
        assert_eq!(set.rejects.len(), 1);
        assert_eq!(set.requests_line, Some(2));
        assert!(facts.iter().all(|f| f.rejects.iter().all(|r| r.message != "ignored")), "untraced functions excluded");
        // One hop deeper: set_channel_participant_status is
        // attached to both classes; error-forwarding calls
        // (non-literal code) are not recorded as rejects.
        for f in facts.iter().filter(|f| matches!(f.tl_ctor.as_str(), "banChatMember" | "setChatMemberStatus")) {
            assert_eq!(f.deeper.len(), 5, "deeper hops attached to {}", f.tl_ctor);
            let deep = &f.deeper[0];
            assert_eq!(deep.td_function, "DialogParticipantManager::set_channel_participant_status");
            assert_eq!(deep.rejects.len(), 1, "forwarding call excluded: {:?}", deep.rejects);
            assert_eq!(deep.rejects[0].message, "Chat info not found");
            assert_eq!(f.deeper[1].td_function, "DialogParticipantManager::set_channel_participant_status_impl");
            assert_eq!(f.deeper[1].rejects[0].message, "Can't promote self");
            assert_eq!(f.deeper[2].td_function, "DialogParticipantManager::restrict_channel_participant");
            assert_eq!(f.deeper[2].rejects[0].code, Some(400), "multiline set_error code parsed");
            assert_eq!(f.deeper[2].rejects[0].message, "Can't restrict self");
            assert_eq!(f.deeper[3].td_function, "EditChannelAdminQuery::send");
            assert_eq!(f.deeper[3].rejects.len(), 1, "nested literal reject via promise_ member: {:?}", f.deeper[3].rejects);
            assert_eq!(f.deeper[3].rejects[0].message, "nested dispatch reject");
            assert_eq!(f.deeper[4].td_function, "EditChannelBannedQuery::send");
            assert!(f.deeper[4].rejects.is_empty(), "terminal dispatch without literal rejects: {:?}", f.deeper[4].rejects);
        }
        // Send-message class: Status::Error rejects scanned in
        // MessagesManager.cpp; no deeper hops for this class.
        let send = facts.iter().find(|f| f.tl_ctor == "sendMessage").expect("send class");
        assert_eq!(send.td_function, "MessagesManager::send_message");
        assert_eq!(send.source_file, "td/td/telegram/MessagesManager.cpp");
        assert_eq!(send.rejects.len(), 2, "{:?}", send.rejects);
        assert_eq!(send.rejects[0].message, "Can't send message without content");
        assert_eq!(send.rejects[1].message, "Chat not found");
        assert!(send.deeper.is_empty(), "no deeper hops for send class");
        let album = facts.iter().find(|f| f.tl_ctor == "sendMessageAlbum").expect("album class");
        assert_eq!(album.rejects.len(), 1);
        assert_eq!(album.rejects[0].message, "There are no messages to send");
        let edit = facts.iter().find(|f| f.tl_ctor == "editMessageText").expect("edit class");
        assert_eq!(edit.rejects.len(), 2, "{:?}", edit.rejects);
        assert_eq!(edit.rejects[0].message, "Message not found");
        assert!(edit.deeper.is_empty());
        let del = facts.iter().find(|f| f.tl_ctor == "deleteMessages").expect("delete class");
        assert_eq!(del.rejects.len(), 1);
        assert_eq!(del.rejects[0].message, "Invalid message identifier");
        assert!(del.deeper.is_empty());
        let fwd = facts.iter().find(|f| f.tl_ctor == "forwardMessages").expect("forward class");
        assert_eq!(fwd.rejects.len(), 1);
        assert_eq!(fwd.rejects[0].message, "There are no messages to forward");
        assert!(fwd.deeper.is_empty());
        let pin = facts.iter().find(|f| f.tl_ctor == "pinChatMessage").expect("pin class");
        assert_eq!(pin.rejects.len(), 1);
        assert!(pin.rejects[0].message.contains("only for self"));
        let forum = facts.iter().find(|f| f.tl_ctor == "createForumTopic").expect("forum class");
        assert_eq!(forum.rejects.len(), 1);
        assert_eq!(forum.rejects[0].message, "Not enough rights to create a topic");
        assert_eq!(forum.source_file, "td/td/telegram/ForumTopicManager.cpp");
        let title = facts.iter().find(|f| f.tl_ctor == "setChatTitle").expect("title class");
        assert_eq!(title.rejects.len(), 2, "{:?}", title.rejects);
        assert_eq!(title.rejects[0].message, "Chat not found");
        assert_eq!(title.source_file, "td/td/telegram/DialogManager.cpp");
        let leave = facts.iter().find(|f| f.tl_ctor == "leaveChat").expect("leave class");
        assert_eq!(leave.td_function, "DialogParticipantManager::set_dialog_participant_status");
        assert_eq!(leave.deeper.len(), 5, "leaveChat shares set-status deeper hops");
        let invite = facts.iter().find(|f| f.tl_ctor == "createChatInviteLink").expect("invite class");
        assert_eq!(invite.rejects.len(), 1);
        assert!(invite.rejects[0].message.contains("Member limit"));
        assert_eq!(invite.deeper.len(), 1, "impl hop attached");
        assert_eq!(invite.deeper[0].td_function, "DialogInviteLinkManager::export_dialog_invite_link_impl");
        assert!(invite.deeper[0].rejects.is_empty(), "impl has no literal rejects");
        let revoke = facts.iter().find(|f| f.tl_ctor == "revokeChatInviteLink").expect("revoke class");
        assert_eq!(revoke.rejects[0].message, "Invite link must be non-empty");
        assert!(revoke.deeper.is_empty());
        let ship = facts.iter().find(|f| f.tl_ctor == "answerShippingQuery").expect("shipping class");
        assert_eq!(ship.source_file, "td/td/telegram/Payments.cpp");
        assert_eq!(ship.rejects.len(), 1);
        assert_eq!(ship.rejects[0].message, "There must be at least one shipping option");
        let cb = facts.iter().find(|f| f.tl_ctor == "answerCallbackQuery").expect("callback class");
        assert!(cb.rejects.is_empty(), "dispatch-only: {:?}", cb.rejects);
        let pre = facts.iter().find(|f| f.tl_ctor == "answerPreCheckoutQuery").expect("precheckout class");
        assert!(pre.rejects.is_empty());
        let story = facts.iter().find(|f| f.tl_ctor == "postStory").expect("story class");
        assert_eq!(story.source_file, "td/td/telegram/StoryManager.cpp");
        assert_eq!(story.rejects.len(), 1);
        assert_eq!(story.rejects[0].message, "Chat not found");
        let delbiz = facts.iter().find(|f| f.tl_ctor == "deleteBusinessStory").expect("delete business story class");
        assert!(delbiz.rejects.is_empty(), "non-literal checks only: {:?}", delbiz.rejects);
        let gift = facts.iter().find(|f| f.tl_ctor == "sendGift").expect("sendGift class");
        assert_eq!(gift.rejects.len(), 1);
        assert_eq!(gift.rejects[0].message, "Gift not found");
        assert_eq!(gift.source_file, "td/td/telegram/StarGiftManager.cpp");
        let refund = facts.iter().find(|f| f.tl_ctor == "refundStarPayment").expect("refund class");
        assert!(refund.rejects.is_empty(), "non-literal checks only: {:?}", refund.rejects);
        let gprem = facts.iter().find(|f| f.tl_ctor == "giftPremiumWithStars").expect("gift premium class");
        assert!(gprem.rejects.is_empty());
        let bname = facts.iter().find(|f| f.tl_ctor == "setBusinessAccountName").expect("business name class");
        assert!(bname.rejects.is_empty(), "non-literal connection check only: {:?}", bname.rejects);
        let transfer = facts.iter().find(|f| f.tl_ctor == "transferBusinessAccountStars").expect("transfer class");
        assert_eq!(transfer.rejects.len(), 1);
        assert!(transfer.rejects[0].message.contains("Telegram Stars"));
        let gprem2 = facts.iter().find(|f| f.tl_ctor == "giftPremiumWithStars").expect("gift premium class rev");
        assert_eq!(gprem2.deeper.len(), 1, "check_payment_amount hop attached: {:?}", gprem2.deeper);
        assert_eq!(gprem2.deeper[0].td_function, "check_payment_amount");
        assert_eq!(gprem2.deeper[0].rejects.len(), 1);
        assert_eq!(gprem2.deeper[0].rejects[0].message, "Invalid amount of the currency specified");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn lambda_body_callees_are_walked_for_reads_and_delegates() {
        // Continuations inside handler/delegate lambdas
        // (PromiseCreator::lambda, get_array_generic parser
        // lambdas) are present in filtered dumps and walked:
        // helper reads and delegate registrations inside
        // LambdaExpr bodies must surface like direct calls.
        let helpers: HashMap<String, String> =
            HashMap::from([("get_integer_arg".into(), "clamp".into())]);
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let objs = vec![json!({"kind": "CXXMethodDecl", "name": "process_x_query", "inner": [
            {"kind": "CompoundStmt", "inner": [
                {"kind": "LambdaExpr", "inner": [
                    {"kind": "CompoundStmt", "inner": [
                        call("get_integer_arg", vec![declref("query"), strlit("limit"), intlit("100")])
                    ]}
                ]}
            ]}
        ]})];
        let facts = handler_facts_from_objs(&objs, &helpers, &consts, &|_| None);
        let read = facts.reads.iter().find(|f| f.field == "limit").expect("lambda-body helper read");
        assert_eq!(read.helper, "get_integer_arg");
        assert!(facts.delegates.iter().any(|d| d == "get_integer_arg"), "lambda-body delegate registered: {:?}", facts.delegates);
    }

    #[test]
    fn query_file_calls_record_multipart_evidence() {
        let helpers: HashMap<String, String> = HashMap::new();
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let query_declref = json!({"kind": "DeclRefExpr", "referencedDecl": {"name": "query"}, "type": {"qualType": "const Query *"}});
        let objs = vec![json!({"kind": "CXXMethodDecl", "name": "process_x_query", "inner": [
            {"kind": "CompoundStmt", "inner": [
                {"kind": "CXXMemberCallExpr", "inner": [
                    {"kind": "MemberExpr", "name": "file", "inner": [query_declref.clone()]},
                    strlit("certificate")
                ]},
                {"kind": "CXXMemberCallExpr", "inner": [
                    {"kind": "MemberExpr", "name": "file", "inner": [query_declref]},
                    declref("field_name")
                ]},
                // Non-Query receiver named file(): no evidence.
                {"kind": "CXXMemberCallExpr", "inner": [
                    {"kind": "MemberExpr", "name": "file", "inner": [declref("archive")]},
                    strlit("ignored")
                ]}
            ]}
        ]})];
        let facts = handler_facts_from_objs(&objs, &helpers, &consts, &|_| None);
        let file_reads: Vec<&Fact> = facts.reads.iter().filter(|f| f.helper == "query-file-arg").collect();
        assert_eq!(file_reads.len(), 2, "literal + dynamic Query::file reads: {:?}", facts.reads.iter().map(|f| (f.field.clone(), f.helper.clone())).collect::<Vec<_>>());
        assert!(file_reads.iter().any(|f| f.field == "certificate"));
        assert!(file_reads.iter().any(|f| f.field == "<dynamic>"));
        assert!(facts.reads.iter().all(|f| f.field != "ignored"), "non-Query file() must not record evidence");
    }

    #[test]
    fn classify_from_synthetic_bodies() {
        let clamp_body = vec![json!({"kind": "CXXMethodDecl", "name": "get_integer_arg", "inner": [
            {"kind": "CompoundStmt", "inner": [call("clamp", vec![declref("value")])]}
        ]})];
        assert_eq!(kind_of(&classify_from_objs(&clamp_body, "get_integer_arg"), "get_integer_arg"), "clamp");
        let reject_body = vec![json!({"kind": "CXXMethodDecl", "name": "get_required_string_arg", "inner": [
            {"kind": "CompoundStmt", "inner": [
                json!({"kind": "MemberExpr", "name": "empty", "inner": []}),
                call("Error", vec![intlit("400")])
            ]}
        ]})];
        assert_eq!(kind_of(&classify_from_objs(&reject_body, "get_required_string_arg"), "get_required_string_arg"), "reject-if-empty");
        let decl_only = vec![json!({"kind": "CXXMethodDecl", "name": "get_integer_arg", "inner": []})];
        assert_eq!(kind_of(&classify_from_objs(&decl_only, "get_integer_arg"), "get_integer_arg"), "no-definition");
    }

    fn mutate_value(v: &mut Value, rng: &mut u64) {
        fn next(rng: &mut u64) -> u64 {
            *rng ^= *rng << 13;
            *rng ^= *rng >> 7;
            *rng ^= *rng << 17;
            *rng
        }
        match v {
            Value::Object(m) => {
                let keys: Vec<String> = m.keys().cloned().collect();
                if !keys.is_empty() {
                    let k = &keys[(next(rng) as usize) % keys.len()];
                    match next(rng) % 3 {
                        0 => {
                            m.remove(k);
                        }
                        1 => {
                            if let Some(val) = m.get_mut(k) {
                                *val = Value::String("mutated".into());
                            }
                        }
                        _ => {
                            if let Some(val) = m.get_mut(k) {
                                mutate_value(val, rng);
                            }
                        }
                    }
                }
            }
            Value::Array(a) => {
                if !a.is_empty() && next(rng) % 2 == 0 {
                    a.remove((next(rng) as usize) % a.len());
                }
                for item in a.iter_mut() {
                    if next(rng) % 3 == 0 {
                        mutate_value(item, rng);
                    }
                }
            }
            _ => {}
        }
    }

    #[test]
    fn walker_cores_never_panic_on_mutated_fixtures() {
        // Non-vacuity: count iterations where cores actually found
        // scoped bodies / emitted fields, and require a healthy
        // fraction - an always-empty walker must fail here.
        let helpers: HashMap<String, String> = HashMap::from([
            ("get_integer_arg".into(), "clamp".into()),
            ("get_required_string_arg".into(), "reject-if-empty".into()),
        ]);
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let mut rng: u64 = 0x1234_5678_9ABC_DEF0;
        let mut reads_seen = 0usize;
        let mut scoped_classified = 0usize;
        let mut serializer_fields_seen = 0usize;
        for _ in 0..256 {
            let mut fixture = handler_fixture(true);
            for obj in fixture.iter_mut() {
                mutate_value(obj, &mut rng);
            }
            // Must not panic; facts, if any, only reference helpers
            // from the registry or direct-query-arg.
            let facts = handler_facts_from_objs(&fixture, &helpers, &consts, &|_| None);
            if !facts.reads.is_empty() {
                reads_seen += 1;
            }
            for f in &facts.reads {
                assert!(
                    helpers.contains_key(&f.helper) || f.helper == "direct-query-arg",
                    "invented helper {}",
                    f.helper
                );
            }
            // Also classify against a get_integer_arg definition
            // fixture so the scoped-classifier arm is exercised.
            let mut clamp_fixture = vec![json!({"kind": "CXXMethodDecl", "name": "get_integer_arg", "inner": [
                {"kind": "CompoundStmt", "inner": [call("clamp", vec![declref("value")])]}
            ]})];
            for obj in clamp_fixture.iter_mut() {
                mutate_value(obj, &mut rng);
            }
            let cvec = classify_from_objs(&clamp_fixture, "get_integer_arg");
            let ckind = kind_of(&cvec, "get_integer_arg");
            if ckind != "no-definition" {
                scoped_classified += 1;
            }
            assert!(
                ["clamp", "reject-if-empty", "reject", "default-if-empty", "coerce-bool", "delegate-parser", "delegate-or-unknown", "no-definition"].contains(&ckind),
                "unexpected classifier kind {}",
                ckind
            );
            // Serializer arm: use the dedicated JsonFake fixture so
            // the target record exists before mutation.
            let mut ser_fixture = vec![json!({"kind": "CXXRecordDecl", "name": "JsonFake", "inner": [
                {"kind": "CXXMethodDecl", "name": "store", "inner": [
                    {"kind": "CompoundStmt", "inner": [
                        {"kind": "CXXOperatorCallExpr", "inner": [
                            {"kind": "ImplicitCastExpr", "inner": [
                                {"kind": "DeclRefExpr", "referencedDecl": {"name": "operator()"},
                                 "type": {"qualType": "JsonObjectScope &(Slice, const long &)"}}
                            ]},
                            strlit("type"), strlit("photo")
                        ]}
                    ]}
                ]}
            ]})];
            for obj in ser_fixture.iter_mut() {
                mutate_value(obj, &mut rng);
            }
            let (fields, _found, _) = serializer_fields_from_objs(&ser_fixture, "JsonFake", &|_| None);
            if !fields.is_empty() {
                serializer_fields_seen += 1;
            }
            let fixture_text = serde_json::to_string(&ser_fixture).unwrap();
            for f in &fields {
                if let Some(cv) = &f.const_value {
                    for part in cv.split('|') {
                        assert!(
                            part == "true" || fixture_text.contains(part),
                            "const_value {part} not present in mutated input"
                        );
                    }
                }
            }
            let _ = inventory_from_objs(&fixture, &|_| None);
        }
        assert!(reads_seen >= 100, "fuzz must exercise real reads, got {reads_seen}/256");
        assert!(scoped_classified >= 50, "classifier scoping must be exercised, got {scoped_classified}/256");
        assert!(serializer_fields_seen >= 50, "serializer walk must be exercised, got {serializer_fields_seen}/256");
    }

    #[test]
    fn metamorphic_reorder_and_unrelated_code_invariance() {
        let helpers: HashMap<String, String> =
            HashMap::from([("get_integer_arg".into(), "clamp".into())]);
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let call_a = call("get_integer_arg", vec![declref("query"), strlit("a"), intlit("1"), intlit("0"), intlit("9")]);
        let call_b = call("get_integer_arg", vec![declref("query"), strlit("b"), intlit("2"), intlit("0"), intlit("9")]);
        let mk = |stmts: Vec<Value>| {
            vec![json!({"kind": "CXXMethodDecl", "name": "process_m", "inner": [
                {"kind": "CompoundStmt", "inner": stmts}
            ]})]
        };
        let f1 = handler_facts_from_objs(&mk(vec![call_a.clone(), call_b.clone()]), &helpers, &consts, &|_| None);
        let f2 = handler_facts_from_objs(&mk(vec![call_b, call_a]), &helpers, &consts, &|_| None);
        let set1: std::collections::BTreeSet<&str> = f1.reads.iter().map(|f| f.field.as_str()).collect();
        let set2: std::collections::BTreeSet<&str> = f2.reads.iter().map(|f| f.field.as_str()).collect();
        assert_eq!(set1, set2, "statement reorder must preserve read set");
        assert_eq!(set1.len(), 2, "reorder fixture must actually produce both reads: {set1:?}");
        // Unrelated extra function must not change classification
        // (classifier scopes to the named definition body only).
        let mut with_extra = vec![json!({"kind": "CXXMethodDecl", "name": "get_integer_arg", "inner": [
            {"kind": "CompoundStmt", "inner": [call("clamp", vec![declref("value")])]}
        ]})];
        with_extra.push(json!({"kind": "CXXMethodDecl", "name": "unrelated", "inner": [
            {"kind": "CompoundStmt", "inner": [call("Error", vec![intlit("400")])]}
        ]}));
        assert_eq!(kind_of(&classify_from_objs(&with_extra, "get_integer_arg"), "get_integer_arg"), "clamp");
        // Discriminating scoping case: target body has NO patterns;
        // the unrelated Error function must not leak into its kind.
        let bare_target = vec![json!({"kind": "CXXMethodDecl", "name": "get_integer_arg", "inner": [
            {"kind": "CompoundStmt", "inner": [declref("value")]}
        ]})];
        let mut discriminating = bare_target.clone();
        discriminating.push(json!({"kind": "CXXMethodDecl", "name": "unrelated", "inner": [
            {"kind": "CompoundStmt", "inner": [call("Error", vec![intlit("400")])]}
        ]}));
        assert_eq!(
            kind_of(&classify_from_objs(&discriminating, "get_integer_arg"), "get_integer_arg"),
            "delegate-or-unknown",
            "unrelated Error body must not leak into scoped classification"
        );
        // Renaming the query parameter drops reads (pinned
        // first_is_query semantics of the real extractor).
        let renamed = vec![json!({"kind": "CompoundStmt", "inner": [
            call("get_integer_arg", vec![declref("q"), strlit("a"), intlit("1"), intlit("0"), intlit("9")])
        ]})];
        let f3 = handler_facts_from_objs(&renamed, &helpers, &consts, &|_| None);
        assert!(f3.reads.is_empty(), "non-query first arg must be dropped");
    }

    #[test]
    fn tl_parser_extracts_constructors() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/test-tmp/tba-tl-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("td_api.tl");
        std::fs::write(&path, "sendMessage chat_id:int53 topic_id:MessageTopic = Message;\ngetMe = User;\nuser#b1b8cc83 flags:# first_name:string is_bot:flags.0?Bool = User;\nfoo#abc123 bar:int32 = Foo; // trailing comment\nbad tokenwithoutcolon = Bad;\ndup a:int32 a:string = Dup;\nvector {t:Type} # [ t ] = Vector t;\nevil12 {t:Type a:int32 = Evil12;\nevil18 {t:Type}zzz a:int32 = Evil18;\nevil1 a:int32:extra = Evil1;\nevil9 ? # [ ] a:int32 = Evil9;\nevil10 {} a:int32 = Evil10;\nevil7 a:int32 = Evil7; garbage\nevil5 a:int32 = Evil5\nevil$ctor a:int32 = EvilDollar;\nevilbad a:!!! = EvilBad;\n// comment skip\n---functions---\n").unwrap();
        let ctors = tl_constructors(&path);
        assert_eq!(ctors.len(), 5, "{ctors:?}");
        assert_eq!(ctors[0].name, "sendMessage");
        assert!(ctors[0].id.is_none());
        assert_eq!(ctors[0].result, "Message");
        assert_eq!(ctors[0].fields.len(), 2);
        assert_eq!(ctors[0].fields[0].name, "chat_id");
        assert_eq!(ctors[0].fields[0].ty, "int53");
        assert_eq!(ctors[1].name, "getMe");
        assert!(ctors[1].fields.is_empty());
        assert_eq!(ctors[2].name, "user");
        assert_eq!(ctors[2].id.as_deref(), Some("b1b8cc83"), "constructor id preserved as provenance");
        assert_eq!(ctors[2].fields.len(), 2, "{ctors:?}");
        assert!(ctors[2].fields.iter().any(|f| f.name == "is_bot" && f.ty == "flags.0?Bool"));
        assert_eq!(ctors[3].name, "foo");
        assert_eq!(ctors[3].id.as_deref(), Some("abc123"));
        assert_eq!(ctors[3].result, "Foo", "trailing comment is not part of the result");
        assert_eq!(ctors[4].name, "vector");
        assert!(ctors[4].fields.is_empty(), "generic header params are not fields: {:?}", ctors[4]);
        assert!(!ctors.iter().any(|c| c.name == "bad" || c.name == "dup"), "malformed lines skipped whole");
        for evil in ["evil12", "evil18", "evil1", "evil9", "evil10", "evil7", "evil5", "evilbad"] {
            assert!(!ctors.iter().any(|c| c.name == evil), "{evil} malformed line must be skipped whole");
        }
        assert!(!ctors.iter().any(|c| c.name.contains('$')), "non-identifier ctor names skipped");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tl_parser_fuzz_invariants_hold() {
        // Deterministic seeded, grammar-structured fuzz (no external
        // crates): mostly-valid ctor lines from name/field/result pools
        // so the parser actually mints, with periodic mutations. Pure
        // token soup would mint ~0 constructors and make the invariants
        // below vacuous; the count assertion guards that.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/test-tmp/tba-tl-fuzz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fuzz.tl");
        let names = ["foo", "bar", "getMe", "sendThing", "user", "x1"];
        let field_types = ["int32", "string", "flags.0?Bool", "int53", "vector<User>", "double"];
        let results = ["Foo", "User", "Message", "Bool"];
        let mut state: u64 = 0x9e3779b97f4a7c15;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut text = String::new();
        for _ in 0..4000 {
            if next() % 20 == 0 {
                text.push_str("vector {t:Type} # [ t ] = Vector t;\n");
                continue;
            }
            let mut line = names[(next() as usize) % names.len()].to_string();
            if next() % 4 == 0 {
                line.push_str(&format!("#{:x}", next() % 0xfffff));
            }
            let nfields = (next() % 4) as usize;
            for fi in 0..nfields {
                line.push_str(&format!(" f{fi}:{}", field_types[(next() as usize) % field_types.len()]));
            }
            if next() % 5 == 0 {
                line.push_str(" flags:#");
            }
            match next() % 10 {
                0 => line.push_str(" badtoken"),
                1 if nfields > 0 => line.push_str(" f0:int32"),
                _ => {}
            }
            let result = if next() % 7 == 0 { "Foo; garbage" } else { results[(next() as usize) % results.len()] };
            line.push_str(&format!(" = {};", result));
            if next() % 11 == 0 {
                line.push_str(" // trailing");
            }
            text.push_str(&line);
            text.push('\n');
        }
        std::fs::write(&path, text).unwrap();
        let ctors = tl_constructors(&path);
        assert!(
            ctors.len() >= 500,
            "structured fuzz must mint many constructors, got {}",
            ctors.len()
        );
        for c in &ctors {
            assert!(is_identifier(&c.name), "ctor name must be identifier: {c:?}");
            assert!(!c.result.is_empty(), "result must be nonempty: {c:?}");
            if let Some(id) = &c.id {
                assert!(!id.is_empty() && id.chars().all(|ch| ch.is_ascii_hexdigit()), "id hex: {c:?}");
            }
            let mut seen = std::collections::BTreeSet::new();
            for f in &c.fields {
                assert!(is_identifier(&f.name), "field name identifier: {c:?}");
                assert!(seen.insert(f.name.clone()), "duplicate field in {c:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_extractor_workers_bounds() {
        assert_eq!(parse_extractor_workers(None), 4);
        assert_eq!(parse_extractor_workers(Some("8".into())), 8);
        assert_eq!(parse_extractor_workers(Some("4".into())), 4);
        assert_eq!(parse_extractor_workers(Some("0".into())), 4);
        assert_eq!(parse_extractor_workers(Some("garbage".into())), 4);
        assert_eq!(parse_extractor_workers(Some("999".into())), 64);
        assert_eq!(parse_extractor_workers(Some(" 4".into())), 4);
        assert_eq!(parse_extractor_workers(Some("-3".into())), 4);
        assert_eq!(parse_extractor_workers(Some("".into())), 4);
        assert_eq!(parse_extractor_workers(Some("99999999999999999999999".into())), 4);
    }

    #[test]
    fn parse_status_rss_extracts() {
        let text = "Name:\ttest\nVmRSS:\t  12345 kB\nVmHWM:\t  67890 kB\nOther:\t1 kB\n";
        assert_eq!(parse_status_rss(text), (Some(12345), Some(67890)));
        assert_eq!(parse_status_rss("nothing here"), (None, None));
        assert_eq!(parse_status_rss("VmRSS: junk\n"), (None, None));
    }

    #[test]
    fn first_arg_slice_conversion_unwrap_gate() {
        // query->arg(...) wrapped in Slice/MutableSlice conversions
        // still registers the Query-first callee; the same member
        // call wrapped in a SliceBuilder construction must not
        // (SliceBuilder never converts to Slice).
        let helpers: HashMap<String, String> = HashMap::new();
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let typed = |name: &str, qt: &str| {
            json!({"kind": "DeclRefExpr", "referencedDecl": {"name": name}, "type": {"qualType": qt}})
        };
        let member_arg = json!({"kind": "CXXMemberCallExpr", "type": {"qualType": "td::Slice"}, "inner": [
            typed("qq", "const Query *"), strlit("sticker_type")
        ]});
        let wrap = |ty: &str, inner: Value| {
            // Real conversion constructions carry a CXXConstructorDecl
            // child first; unwrap must skip it to reach the value.
            json!({"kind": "CXXConstructExpr", "type": {"qualType": ty}, "inner": [
                {"kind": "CXXConstructorDecl"}, inner
            ]})
        };
        let make_fixture = |arg: Value| {
            vec![json!({"kind": "CXXMethodDecl", "name": "process_x_query", "inner": [
                {"kind": "CompoundStmt", "inner": [
                    call("update_allowed_update_types", vec![arg])
                ]}
            ]})]
        };
        let client_methods: BTreeSet<String> =
            ["update_allowed_update_types".to_string()].into_iter().collect();
        let slice_wrapped = wrap("td::Slice", wrap("td::MutableSlice", member_arg.clone()));
        let facts = handler_facts_from_objs_cm(
            &make_fixture(slice_wrapped), &helpers, &consts, &|_| None, &client_methods, true,
        );
        assert!(
            facts.delegates.iter().any(|d| d == "update_allowed_update_types"),
            "Slice-wrapped query->arg must register: {:?}",
            facts.delegates
        );
        let builder_wrapped = wrap("td::SliceBuilder", member_arg);
        let facts = handler_facts_from_objs_cm(
            &make_fixture(builder_wrapped), &helpers, &consts, &|_| None, &client_methods, true,
        );
        assert!(
            !facts.delegates.iter().any(|d| d == "update_allowed_update_types"),
            "SliceBuilder-wrapped arg must not register: {:?}",
            facts.delegates
        );
    }

    #[test]
    fn const_value_json_types_require_exact_token() {
        // const_value_of: JsonTrue/JsonBool constructions give const
        // values only for exact type tokens; wrapper types whose names
        // merely contain those substrings must not.
        let write = |key: &str, value: Value| {
            json!({"kind": "CXXOperatorCallExpr", "inner": [
                {"kind": "ImplicitCastExpr", "inner": [
                    {"kind": "DeclRefExpr", "referencedDecl": {"name": "operator()"},
                     "type": {"qualType": "JsonObjectScope &(Slice, const long &)"}}
                ]},
                strlit(key), value
            ]})
        };
        let construct = |ty: &str, inner: Value| {
            json!({"kind": "CXXConstructExpr", "type": {"qualType": ty}, "inner": [inner]})
        };
        let callee_decl = json!({"kind": "DeclRefExpr", "referencedDecl": {"name": "JsonBool"}});
        let flag_value = json!({"kind": "CXXConstructExpr", "type": {"qualType": "td::JsonBool"},
            "inner": [callee_decl.clone(), strlit("yes")]});
        let wrapped_value = json!({"kind": "CXXConstructExpr", "type": {"qualType": "MyJsonBoolWrapper"},
            "inner": [callee_decl, strlit("yes")]});
        let objs = vec![json!({"kind": "CXXRecordDecl", "name": "JsonFake", "inner": [
            {"kind": "CXXMethodDecl", "name": "store", "inner": [
                {"kind": "CompoundStmt", "inner": [
                    write("flag", flag_value),
                    write("wrapped", wrapped_value),
                    write("truthy", construct("MyJsonTrueWrapper", strlit("x")))
                ]}
            ]}
        ]})];
        let (fields, found, _) = serializer_fields_from_objs(&objs, "JsonFake", &|_| None);
        assert!(found);
        assert_eq!(fields.len(), 3);
        let flag = fields.iter().find(|f| f.key == "flag").expect("flag field");
        let wrapped = fields.iter().find(|f| f.key == "wrapped").expect("wrapped field");
        let truthy = fields.iter().find(|f| f.key == "truthy").expect("truthy field");
        assert_eq!(flag.const_value.as_deref(), Some("yes"));
        assert_eq!(wrapped.const_value, None);
        assert_eq!(truthy.const_value, None, "MyJsonTrueWrapper must not read as JsonTrue");
    }

    #[test]
    fn dump_cache_read_prunes_loc_and_ranges() {
        // ctx.dump on a cache hit returns pruned trees (loc dropped,
        // range/expansionLoc reduced to line-attribution keys) while
        // line_at results are preserved.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("target/test-tmp/tba-dump-prune-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dump = json!([{"kind": "CXXMethodDecl", "name": "store",
            "loc": {"line": 3},
            "range": {"begin": {"line": 15, "offset": 100, "expansionLoc": {"line": 93, "offset": 250, "file": "x"}},
                      "end": {"line": 99}},
            "inner": []}]);
        std::fs::write(
            dir.join("Client__store.json"),
            serde_json::to_string(&dump).unwrap(),
        )
        .unwrap();
        let ctx = Ctx {
            root: PathBuf::new(),
            dump_dir: dir.clone(),
            entry_dir: String::new(),
            entry_args: vec![],
            refresh: false,
            line_starts: vec![0],
            client_methods: BTreeSet::new(),
        };
        let objs = ctx.dump("Client::store").expect("dump");
        assert_eq!(objs.len(), 1);
        let orig = &dump[0];
        assert_eq!(ctx.line_at(&objs[0]), Some(93));
        assert_eq!(ctx.line_at(&objs[0]), ctx.line_at(orig));
        let mut nodes: Vec<&Value> = Vec::new();
        walk(&objs[0], &mut nodes);
        for n in &nodes {
            if let Value::Object(m) = n {
                assert!(!m.contains_key("loc"), "loc pruned on dump read");
            }
        }
        // Trailing garbage after a valid array must be an error on
        // both the ctx.dump cache path and the streaming path (the
        // old from_reader::<Vec<_>> parse checked the stream end).
        std::fs::write(
            dir.join("Client__store.json"),
            format!("{}GARBAGE-TRAILING", serde_json::to_string(&dump).unwrap()),
        )
        .unwrap();
        let err = ctx.dump("Client::store").expect_err("trailing garbage must fail");
        assert!(err.contains("trailing"), "diagnostic mentions trailing: {err}");
        let serr = stream_dump_pruned_matching(&ctx, "Client::store", |_| true)
            .expect_err("streaming trailing garbage must fail");
        assert!(serr.contains("trailing"), "stream diagnostic mentions trailing: {serr}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn streaming_scoped_subtrees_prunes_loc_and_ranges() {
        // Cached array dump with the target record nested inside a
        // template element: streaming extraction must find it, drop
        // `loc` keys, and reduce range/expansionLoc to begin line/offset.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("target/test-tmp/tba-stream-scoped-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dump = json!([{"kind": "ClassTemplateDecl", "inner": [
            {"kind": "CXXRecordDecl", "name": "JsonFake",
             "loc": {"line": 1},
             "range": {"begin": {"line": 10, "offset": 5, "extra": 9,
                                   "expansionLoc": {"line": 6841, "offset": 269152, "file": "x"}},
                       "end": {"line": 99}},
             "expansionLoc": {"begin": {"line": 42, "offset": 7, "extra": 1}},
             "inner": [
                {"kind": "CXXMethodDecl", "name": "store", "loc": {"line": 2},
                 "range": {"begin": {"line": 15, "offset": 100},
                            "expansionLoc": {"begin": {"line": 93, "offset": 250, "extra": 1}}},
                 "inner": [
                    {"kind": "CompoundStmt", "inner": []}
                 ]}
             ]}
        ]}]);
        std::fs::write(
            dir.join("Client__JsonFake.json"),
            serde_json::to_string(&dump).unwrap(),
        )
        .unwrap();
        let ctx = Ctx {
            root: PathBuf::new(),
            dump_dir: dir.clone(),
            entry_dir: String::new(),
            entry_args: vec![],
            refresh: false,
            line_starts: vec![0],
            client_methods: BTreeSet::new(),
        };
        let scoped = streaming_scoped_subtrees(&ctx, "Client::JsonFake", "JsonFake")
            .expect("stream extraction");
        assert_eq!(scoped.len(), 1, "template element retained whole (pruned)");
        let mut nodes: Vec<&Value> = Vec::new();
        walk(&scoped[0], &mut nodes);
        assert!(nodes.iter().any(|n| kind(n) == "CXXRecordDecl" && n.get("name").and_then(|v| v.as_str()) == Some("JsonFake")));
        for n in &nodes {
            if let Value::Object(m) = n {
                assert!(!m.contains_key("loc"), "loc must be pruned: {m:?}");
                if let Some(Value::Object(range)) = m.get("range") {
                    let begin = range.get("begin").and_then(|b| b.as_object()).expect("begin");
                    assert!(begin.contains_key("line") && begin.contains_key("offset"));
                    assert!(!begin.contains_key("extra"), "range begin pruned: {begin:?}");
                    if range.contains_key("end") {
                        assert_eq!(
                            range.get("end").and_then(|e| e.get("line")).and_then(|v| v.as_i64()),
                            Some(99),
                            "range end line retained for deep_loc fallback: {range:?}"
                        );
                    }
                }
                if let Some(Value::Object(el)) = m.get("expansionLoc") {
                    if let Some(begin) = el.get("begin").and_then(|b| b.as_object()) {
                        assert!(matches!(begin.get("line").and_then(|v| v.as_i64()), Some(42) | Some(93)));
                        assert!(!begin.contains_key("extra"));
                    } else {
                        // Flat shape (begin.expansionLoc {line,offset}):
                        // line retained, other keys pruned away.
                        assert_eq!(el.get("line").and_then(|v| v.as_i64()), Some(6841));
                        assert!(!el.contains_key("file"));
                    }
                }
            }
        }
        // line_at equivalence on pruned vs original nodes: flat
        // begin.expansionLoc and nested expansionLoc.begin shapes.
        let mut orig_nodes: Vec<&Value> = Vec::new();
        walk(&dump, &mut orig_nodes);
        let orig_rec = orig_nodes
            .iter()
            .find(|n| kind(n) == "CXXRecordDecl" && n.get("name").and_then(|v| v.as_str()) == Some("JsonFake"))
            .expect("orig record");
        let pruned_rec = nodes
            .iter()
            .find(|n| kind(n) == "CXXRecordDecl" && n.get("name").and_then(|v| v.as_str()) == Some("JsonFake"))
            .expect("pruned record");
        assert_eq!(ctx.line_at(pruned_rec), Some(6841));
        assert_eq!(ctx.line_at(pruned_rec), ctx.line_at(orig_rec));
        let orig_store = orig_nodes
            .iter()
            .find(|n| kind(n) == "CXXMethodDecl" && n.get("name").and_then(|v| v.as_str()) == Some("store"))
            .expect("orig store");
        let pruned_store = nodes
            .iter()
            .find(|n| kind(n) == "CXXMethodDecl" && n.get("name").and_then(|v| v.as_str()) == Some("store"))
            .expect("pruned store");
        assert_eq!(ctx.line_at(pruned_store), Some(93));
        assert_eq!(ctx.line_at(pruned_store), ctx.line_at(orig_store));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn serializer_scope_write_requires_exact_token() {
        // In variable-key expansion, an operator() write inside the
        // delegate counts only when its callee type carries the exact
        // JsonObjectScope token (no string-literal fallback here since
        // the key is a parameter). A MyJsonObjectScopeWrapper-typed
        // operator() must not produce a variable key.
        let make_delegate = |scope_ty: &str| {
            vec![json!({"kind": "CXXMethodDecl", "name": "json_store_x", "inner": [
                {"kind": "ParmVarDecl", "name": "key", "type": {"qualType": "td::Slice"}},
                {"kind": "ParmVarDecl", "name": "value", "type": {"qualType": "int"}},
                {"kind": "CompoundStmt", "inner": [
                    {"kind": "CXXOperatorCallExpr", "inner": [
                        {"kind": "ImplicitCastExpr", "inner": [
                            {"kind": "DeclRefExpr", "referencedDecl": {"name": "operator()"},
                             "type": {"qualType": scope_ty}}
                        ]},
                        declref("object"), declref("key"), declref("value")
                    ]}
                ]}
            ]})]
        };
        let scoped_site = call("json_store_x", vec![strlit("field_name"), declref("value")]);
        let mut scoped_nodes: Vec<&Value> = Vec::new();
        walk(&scoped_site, &mut scoped_nodes);
        let fields = variable_key_fields(
            &make_delegate("JsonObjectScope &(Slice, const long &)"),
            &scoped_nodes,
            "json_store_x",
            &|_| None,
        );
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].key, "field_name");
        let fields = variable_key_fields(
            &make_delegate("MyJsonObjectScopeWrapper &(Slice, const long &)"),
            &scoped_nodes,
            "json_store_x",
            &|_| None,
        );
        assert!(fields.is_empty(), "wrapper-typed operator() must not count as scope write");

        // Same gate at the collect_object_writes site: with no literal
        // in the idx1/2 slots, only the exact-token callee type makes
        // the write count (deep literal in arg 3 is then extracted).
        let make_record = |scope_ty: &str| {
            vec![json!({"kind": "CXXRecordDecl", "name": "JsonFake", "inner": [
                {"kind": "CXXMethodDecl", "name": "store", "inner": [
                    {"kind": "CompoundStmt", "inner": [
                        {"kind": "CXXOperatorCallExpr", "inner": [
                            {"kind": "ImplicitCastExpr", "inner": [
                                {"kind": "DeclRefExpr", "referencedDecl": {"name": "operator()"},
                                 "type": {"qualType": scope_ty}}
                            ]},
                            declref("dyn_key"), declref("dyn_value"), strlit("deep_key")
                        ]}
                    ]}
                ]}
            ]})]
        };
        let (fields, found, _) = serializer_fields_from_objs(
            &make_record("JsonObjectScope &(Slice, const long &)"),
            "JsonFake",
            &|_| None,
        );
        assert!(found);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].key, "deep_key");
        let (fields, found, _) = serializer_fields_from_objs(
            &make_record("MyJsonObjectScopeWrapper &(Slice, const long &)"),
            "JsonFake",
            &|_| None,
        );
        assert!(found);
        assert!(fields.is_empty(), "wrapper-typed operator() must not count as collect write");
    }

    #[test]
    fn variable_key_fields_slice_param_gate() {
        // A json_store_* delegate whose key parameter is Slice-typed
        // contributes variable keys from call-site literals; a
        // SliceBuilder-typed parameter must not (token-exact gate).
        let make_delegate = |param_ty: &str| {
            vec![json!({"kind": "CXXMethodDecl", "name": "json_store_x", "inner": [
                {"kind": "ParmVarDecl", "name": "key", "type": {"qualType": param_ty}},
                {"kind": "ParmVarDecl", "name": "value", "type": {"qualType": "int"}},
                {"kind": "CompoundStmt", "inner": [
                    call("object", vec![declref("key"), declref("value")])
                ]}
            ]})]
        };
        let scoped_site = call("json_store_x", vec![strlit("field_name"), declref("value")]);
        let mut scoped_nodes: Vec<&Value> = Vec::new();
        walk(&scoped_site, &mut scoped_nodes);
        let fields = variable_key_fields(
            &make_delegate("td::Slice"),
            &scoped_nodes,
            "json_store_x",
            &|_| None,
        );
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].key, "field_name");
        let fields = variable_key_fields(
            &make_delegate("td::SliceBuilder"),
            &scoped_nodes,
            "json_store_x",
            &|_| None,
        );
        assert!(fields.is_empty(), "SliceBuilder param must not gate in");
    }

    #[test]
    fn sig_has_token_is_exact() {
        assert!(sig_has_token("td::Slice", "Slice"));
        assert!(sig_has_token("const td::MutableSlice &", "MutableSlice"));
        assert!(sig_has_token("std::basic_string<char>", "basic_string"));
        assert!(sig_has_token("td::MutableCSlice", "MutableCSlice"));
        assert!(sig_has_token("td::JsonString", "JsonString"));
        assert!(sig_has_token("getJsonString()", "getJsonString"));
        assert!(!sig_has_token("getJsonString()", "JsonString"));
        assert!(sig_has_token("td::JsonString (void)", "JsonString"));
        assert!(!sig_has_token("VirtuallyJsonableString", "JsonString"));
        assert!(!sig_has_token("td::SliceBuilder", "Slice"));
        assert!(!sig_has_token("td::MutableSlice", "Slice"));
        assert!(!sig_has_token("MyJsonObjectScopeWrapper", "JsonObjectScope"));
        assert!(sig_has_token("JsonObjectScope &", "JsonObjectScope"));
        assert!(is_query_type("const Query *"));
        assert!(!is_query_type("InputInlineQueryResult *"));
    }

    #[test]
    fn normalize_type_sig_characterization() {
        // Documented behavior (EXTRACTION.md typesig residual): lambda
        // locations are stripped (checkout-path independence), const
        // prefixes and `&` are removed, whitespace is collapsed away.
        assert_eq!(normalize_type_sig("const Query *"), "Query*");
        assert_eq!(normalize_type_sig("td::JsonValue &&"), "td::JsonValue");
        assert_eq!(normalize_type_sig("const td::JsonObject &"), "td::JsonObject");
        assert_eq!(
            normalize_type_sig("auto (lambda at /checkout/x/File.cpp:10:3)"),
            "auto"
        );
        // Ref-only distinctions collapse BY DESIGN: preserving const/ref
        // markers was tried on the pinned corpus and lost one tl_schema
        // Equal (115 -> 114, call-site arg types are often less cv/ref
        // qualified than declarations), so stripping is retained.
        assert_eq!(
            normalize_type_sig("const X &"),
            normalize_type_sig("X &&"),
        );
        assert_eq!(normalize_type_sig("X"), normalize_type_sig("const X"));
        // Edge quirks (0 occurrences in the pinned dumps): an unclosed
        // lambda annotation truncates the rest; `const` without a
        // trailing space is not stripped (the replace is literal).
        assert_eq!(normalize_type_sig("auto (lambda at /x"), "auto");
        assert_eq!(normalize_type_sig("const"), "const");
        assert_eq!(normalize_type_sig("X const"), "Xconst");
    }

    #[test]
    fn overloads_classify_by_signature_arity() {
        // Two overloads of the same spelling with different bodies:
        // arity 2 (query,name) rejects; arity 5 clamp-with-defaults.
        let parm = |n: &str| json!({"kind": "ParmVarDecl", "name": n});
        let decl2 = json!({"kind": "CXXMethodDecl", "name": "get_thing", "inner": [
            parm("q"), parm("name"),
            {"kind": "CompoundStmt", "inner": [
                json!({"kind": "MemberExpr", "name": "empty", "inner": []}),
                call("Error", vec![intlit("400")])
            ]}
        ]});
        let decl5 = json!({"kind": "CXXMethodDecl", "name": "get_thing", "inner": [
            parm("q"), parm("name"), parm("d"), parm("lo"), parm("hi"),
            {"kind": "CompoundStmt", "inner": [call("clamp", vec![declref("value")])]}
        ]});
        let facts = classify_from_objs(&[decl2, decl5], "get_thing");
        assert_eq!(facts.len(), 2);
        assert_eq!(kind_of(&facts, "get_thing/2:none"), "reject-if-empty");
        assert_eq!(kind_of(&facts, "get_thing/5:none"), "clamp");
        // Handler resolution by call arity.
        let helpers: HashMap<String, String> = facts.iter().map(|f| (f.name.clone(), f.kind.clone())).collect();
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let handler = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "CompoundStmt", "inner": [
                call("get_thing", vec![declref("query"), strlit("a")]),
                call("get_thing", vec![declref("query"), strlit("b"), intlit("1"), intlit("0"), intlit("9")])
            ]}
        ]})];
        let hf = handler_facts_from_objs(&handler, &helpers, &consts, &|_| None);
        let ra = hf.reads.iter().find(|f| f.field == "a").expect("arity2 read");
        let rb = hf.reads.iter().find(|f| f.field == "b").expect("arity5 read");
        assert_eq!(ra.helper, "get_thing/2:none");
        assert_eq!(rb.helper, "get_thing/5:none");
    }

    fn count_nodes(v: &Value) -> usize {
        match v {
            Value::Object(m) => 1 + m.values().map(count_nodes).sum::<usize>(),
            Value::Array(a) => 1 + a.iter().map(count_nodes).sum::<usize>(),
            _ => 1,
        }
    }

    /// Greedy deletion minimizer over JSON trees: repeatedly
    /// try removing each array element / object key (deepest
    /// first); keep a removal only while `pred` still holds on
    /// the whole candidate. Operates on clones to avoid borrow
    /// conflicts with the whole-fixture predicate.
    fn minimize_value<F: Fn(&Value) -> bool>(root: &mut Value, pred: &F) {
        fn paths(v: &Value, cur: &mut Vec<PathSeg>, out: &mut Vec<Vec<PathSeg>>) {
            match v {
                Value::Object(m) => {
                    for (k, child) in m {
                        cur.push(PathSeg::Key(k.clone()));
                        out.push(cur.clone());
                        paths(child, cur, out);
                        cur.pop();
                    }
                }
                Value::Array(a) => {
                    for (i, child) in a.iter().enumerate() {
                        cur.push(PathSeg::Idx(i));
                        out.push(cur.clone());
                        paths(child, cur, out);
                        cur.pop();
                    }
                }
                _ => {}
            }
        }
        #[derive(Clone)]
        enum PathSeg {
            Key(String),
            Idx(usize),
        }
        fn remove_at(root: &mut Value, path: &[PathSeg]) -> bool {
            if path.is_empty() {
                return false;
            }
            match &path[0] {
                PathSeg::Key(k) => {
                    if path.len() == 1 {
                        if let Value::Object(m) = root {
                            return m.remove(k).is_some();
                        }
                        false
                    } else if let Value::Object(m) = root {
                        match m.get_mut(k) {
                            Some(child) => remove_at(child, &path[1..]),
                            None => false,
                        }
                    } else {
                        false
                    }
                }
                PathSeg::Idx(i) => {
                    if path.len() == 1 {
                        if let Value::Array(a) = root {
                            if *i < a.len() {
                                a.remove(*i);
                                return true;
                            }
                        }
                        false
                    } else if let Value::Array(a) = root {
                        match a.get_mut(*i) {
                            Some(child) => remove_at(child, &path[1..]),
                            None => false,
                        }
                    } else {
                        false
                    }
                }
            }
        }
        for _pass in 0..1000 {
            let mut all_paths: Vec<Vec<PathSeg>> = Vec::new();
            paths(root, &mut Vec::new(), &mut all_paths);
            all_paths.sort_by_key(|p| std::cmp::Reverse(p.len()));
            let mut changed = false;
            for path in &all_paths {
                let mut candidate = root.clone();
                if remove_at(&mut candidate, path) && pred(&candidate) {
                    *root = candidate;
                    changed = true;
                    break;
                }
            }
            if !changed {
                break;
            }
        }
    }

    #[test]
    fn answer_kinds_only_from_answer_query_first_arg() {
        let construct = |ty: &str| {
            json!({"kind": "CXXConstructExpr", "type": {"qualType": ty}, "inner": []})
        };
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "CompoundStmt", "inner": [
                // Direct bool answer.
                call("answer_query", vec![construct("td::JsonTrue"), declref("query")]),
                // String answer wrapper.
                call("answer_query", vec![construct("td::VirtuallyJsonableString"), declref("query")]),
                // Serializer-field JsonTrue outside answer_query: must NOT count.
                call("object", vec![strlit("is_premium"), construct("td::JsonTrue")])
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        assert!(facts.answer_kinds.contains(&"true".to_string()), "{:?}", facts.answer_kinds);
        assert!(facts.answer_kinds.contains(&"string".to_string()), "{:?}", facts.answer_kinds);
        assert_eq!(facts.answer_kinds.len(), 2, "field-level JsonTrue must not leak: {:?}", facts.answer_kinds);
    }

    #[test]
    fn answer_kinds_wrapper_types_do_not_count() {
        // Exact-token gate: wrapper constructions whose type names
        // merely contain JsonTrue/JsonString/JsonInt substrings must
        // not register answer kinds; td::JsonInt does.
        let construct = |ty: &str| {
            json!({"kind": "CXXConstructExpr", "type": {"qualType": ty}, "inner": []})
        };
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "CompoundStmt", "inner": [
                call("answer_query", vec![construct("td::JsonInt"), declref("query")]),
                call("answer_query", vec![construct("MyJsonIntWrapper"), declref("query")]),
                call("answer_query", vec![construct("MyJsonStringWrapper"), declref("query")]),
                call("answer_query", vec![construct("MyJsonTrueWrapper"), declref("query")])
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        assert_eq!(facts.answer_kinds, vec!["int".to_string()], "{:?}", facts.answer_kinds);
    }

    #[test]
    fn dispatch_answers_attribute_by_method_name_branch() {
        let construct = |ty: &str| {
            json!({"kind": "CXXConstructExpr", "type": {"qualType": ty}, "inner": []})
        };
        let method_cmp = |name: &str| {
            json!({"kind": "BinaryOperator", "opcode": "==", "inner": [
                call("method", vec![]), strlit(name)
            ]})
        };
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "on_message_send_succeeded", "inner": [
            {"kind": "CompoundStmt", "inner": [
                // if (method()=="copymessage" || method()=="forwardmessages")
                //   answer JsonMessageId  else-branch JsonMessage (not attributed)
                {"kind": "IfStmt", "inner": [
                    {"kind": "BinaryOperator", "opcode": "||", "inner": [
                        method_cmp("copymessage"), method_cmp("forwardmessages")
                    ]},
                    {"kind": "CompoundStmt", "inner": [
                        call("answer_query", vec![construct("JsonMessageId"), declref("query")])
                    ]},
                    {"kind": "CompoundStmt", "inner": [
                        call("answer_query", vec![construct("JsonMessage"), declref("query")])
                    ]}
                ]},
                // Non-method comparison: must not attribute.
                {"kind": "IfStmt", "inner": [
                    {"kind": "BinaryOperator", "opcode": "==", "inner": [
                        declref("code"), intlit("200")
                    ]},
                    {"kind": "CompoundStmt", "inner": [construct("JsonChat")]}
                ]}
            ]}
        ]})];
        let attributed = dispatch_answers_from_objs(&fixture);
        let cm = attributed.get("copymessage").expect("copymessage attribution");
        assert!(cm.contains("JsonMessageId"), "{cm:?}");
        assert!(!cm.contains("JsonMessage"), "else-branch serializer must not leak: {cm:?}");
        let fm = attributed.get("forwardmessages").expect("forwardmessages attribution");
        assert!(fm.contains("JsonMessageId"), "{fm:?}");
        assert!(!attributed.contains_key("code"), "non-method comparisons must not attribute");
    }

    #[test]
    fn dispatch_discovery_requires_method_cmp_and_answer_query() {
        let text = r#"
void Client::on_message_send_succeeded(object_ptr<td_api::message> &&message, int64 old_message_id) {
  if (query.query->method() == "copymessage") {
    answer_query(JsonMessageId(new_message_id), std::move(query.query));
  }
}
td::Status Client::process_plain_query(PromisedQueryPtr &query) {
  if (query->method() == "plain") {
    return td::Status::OK();
  }
  return td::Status::Error(400, "x");
}
void Client::answer_only(PromisedQueryPtr query) {
  answer_query(td::JsonTrue(), std::move(query));
}
"#;
        let fns = dispatch_answer_functions(text);
        assert_eq!(fns, vec!["on_message_send_succeeded".to_string()], "{fns:?}");
    }

    #[test]
    fn json_store_delegates_scoped_to_target_record() {
        // Sibling nested class in the same dump calls json_store_rarity;
        // the target class calls only json_store_string. Collection
        // must not leak the sibling's delegate into the target.
        let mut fixture = vec![
            json!({"kind": "CXXRecordDecl", "name": "JsonTarget", "inner": [
                {"kind": "CXXMethodDecl", "name": "store", "inner": [
                    {"kind": "CompoundStmt", "inner": [
                        call("json_store_string", vec![declref("field"), declref("value")])
                    ]}
                ]}
            ]}),
            json!({"kind": "CXXRecordDecl", "name": "JsonSibling", "inner": [
                {"kind": "CXXMethodDecl", "name": "store", "inner": [
                    {"kind": "CompoundStmt", "inner": [
                        call("json_store_rarity", vec![declref("value")]),
                        call("json_store_string", vec![declref("field"), declref("value")])
                    ]}
                ]}
            ]}),
        ];
        // Out-of-line store definition for JsonTarget (previousDecl
        // links to the in-record declaration id "0xTGT"): its
        // json_store_rarity call belongs to the target. A sibling
        // out-of-line store (previousDecl "0xOTHER") must not leak.
        let mut fixture2 = fixture.clone();
        fixture[0]["inner"][0]["id"] = json!("0xTGT");
        fixture2[0]["inner"][0]["id"] = json!("0xTGT");
        fixture2.push(json!({"kind": "CXXMethodDecl", "name": "store", "id": "0xDEF", "previousDecl": "0xTGT", "inner": [
            {"kind": "ParmVarDecl", "name": "scope"},
            {"kind": "CompoundStmt", "inner": [
                call("json_store_rarity", vec![declref("value")])
            ]}
        ]}));
        fixture2.push(json!({"kind": "CXXMethodDecl", "name": "store", "id": "0xDEF2", "previousDecl": "0xOTHER", "inner": [
            {"kind": "ParmVarDecl", "name": "scope"},
            {"kind": "CompoundStmt", "inner": [
                call("json_store_permissions", vec![declref("value")])
            ]}
        ]}));
        let delegates2 = json_store_delegates_in(&fixture2, "JsonTarget");
        assert!(delegates2.contains(&"json_store_string".to_string()), "{delegates2:?}");
        assert!(delegates2.contains(&"json_store_rarity".to_string()), "out-of-line store delegates must be included: {delegates2:?}");
        assert!(!delegates2.contains(&"json_store_permissions".to_string()), "sibling out-of-line store must not leak: {delegates2:?}");

        let delegates = json_store_delegates_in(&fixture, "JsonTarget");
        assert_eq!(delegates, vec!["json_store_string".to_string()], "{delegates:?}");
        let sibling = json_store_delegates_in(&fixture, "JsonSibling");
        assert!(sibling.contains(&"json_store_rarity".to_string()), "{sibling:?}");
        assert!(json_store_delegates_in(&fixture, "JsonMissing").is_empty());
    }

    #[test]
    fn variable_key_delegate_fields_substitute_callsite_literals() {
        let parm = |n: &str| json!({"kind": "ParmVarDecl", "name": n, "type": {"qualType": "td::Slice"}});
        let delegate = vec![json!({"kind": "CXXMethodDecl", "name": "json_store_message_sender", "inner": [
            parm("object"), parm("sender"), parm("user_key"), parm("chat_key"),
            {"kind": "CompoundStmt", "inner": [
                // user_key write inside an IfStmt branch: conditional.
                {"kind": "IfStmt", "inner": [
                    {"kind": "BinaryOperator", "opcode": "!=", "inner": [declref("sender"), intlit("0")]},
                    {"kind": "CompoundStmt", "inner": [
                        call("object", vec![declref("user_key"), declref("u")])
                    ]}
                ]},
                // chat_key write inside a switch case: conditional.
                {"kind": "SwitchStmt", "inner": [
                    declref("sender"),
                    {"kind": "CompoundStmt", "inner": [
                        {"kind": "CaseStmt", "inner": [intlit("1")]},
                        call("object", vec![declref("chat_key"), declref("c")])
                    ]}
                ]},
                call("object", vec![strlit("type"), strlit("user")])
            ]}
        ]})];
        let site1 = call("json_store_message_sender", vec![
            declref("object"), declref("sender"), strlit("receiver_user"), strlit("receiver_chat")]);
        let site2 = call("json_store_message_sender", vec![
            declref("object"), declref("sender"), declref("dynamic_key"), strlit("actor_chat")]);
        let scoped: Vec<&Value> = vec![&site1, &site2];
        let fields = variable_key_fields(&delegate, &scoped, "json_store_message_sender", &|_| None);
        let keys: Vec<&str> = fields.iter().map(|f| f.key.as_str()).collect();
        assert!(keys.contains(&"receiver_user"), "{keys:?}");
        assert!(keys.contains(&"receiver_chat"), "{keys:?}");
        assert!(keys.contains(&"actor_chat"), "{keys:?}");
        assert!(!keys.contains(&"type"), "literal-key writes are not variable-key fields: {keys:?}");
        assert!(fields.iter().all(|f| f.via == "json_store_message_sender"));
        // Conditional writes carry their branch condition lines
        // (synthetic line_of returns None -> 0 placeholder).
        let ru = fields.iter().find(|f| f.key == "receiver_user").expect("receiver_user field");
        assert_eq!(ru.conditions, vec![0], "if-guarded write conditions: {:?}", ru.conditions);
        let rc = fields.iter().find(|f| f.key == "receiver_chat").expect("receiver_chat field");
        assert_eq!(rc.conditions, vec![0], "switch-guarded write conditions: {:?}", rc.conditions);
    }

    #[test]
    fn primary_request_types_from_send_request_make_object() {
        let make_obj = |ty: &str| {
            json!({"kind": "CallExpr", "type": {"qualType": ty}, "inner": [
                {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                declref("chat_id")
            ]})
        };
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "CompoundStmt", "inner": [
                {"kind": "DeclStmt", "inner": [
                    {"kind": "VarDecl", "name": "chat_id", "inner": [call("arg", vec![strlit("chat_id")])]}
                ]},
                // Nested make_object (messageSenderChat payload) must
                // NOT become primary; only the outermost dispatched
                // construction (banChatMember) counts.
                call("send_request", vec![
                    json!({"kind": "CallExpr", "type": {"qualType": "td::object_ptr<td::td_api::banChatMember>"}, "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                        make_obj("td::object_ptr<td::td_api::messageSenderChat>")
                    ]}),
                    declref("callback")
                ]),
                call("do_send_message", vec![
                    make_obj("td::object_ptr<td::td_api::inputMessageText>"),
                    declref("query")
                ]),
                // Single-value CXXConstructExpr wrapper (td::Slice
                // from MutableSlice): len-2 peel must reach the var.
                call("send_request", vec![
                    json!({"kind": "CallExpr", "type": {"qualType": "td::object_ptr<td::td_api::location>"}, "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                        call("to_double", vec![json!({"kind": "CXXConstructExpr", "inner": [
                            {"kind": "DeclRefExpr", "referencedDecl": {"name": "Slice"}},
                            declref("chat_id")
                        ]})])
                    ]}),
                    declref("callback")
                ]),
                // Positional tracing: banChatMember(chat_id_var, true)
                // - first arg traces to documented field chat_id.
                call("send_request", vec![
                    json!({"kind": "CallExpr", "type": {"qualType": "td::object_ptr<td::td_api::banChatMember>"}, "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                        call("to_double", vec![declref("chat_id")]),
                        {"kind": "CXXBoolLiteralExpr", "value": true}
                    ]}),
                    declref("callback")
                ]),
                // Referenced but never dispatched: not primary.
                make_obj("td::object_ptr<td::td_api::formattedText>"),
                // Gate-resolved chat member: chat_info->supergroup_id
                // traces to documented chat_id (bound above).
                call("send_request", vec![
                    json!({"kind": "CallExpr", "type": {"qualType": "td::object_ptr<td::td_api::setSupergroupStickerSet>"}, "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                        {"kind": "MemberExpr", "name": "supergroup_id", "inner": [declref("chat_info")]},
                        intlit("0")
                    ]}),
                    declref("callback")
                ])
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        assert!(facts.primary_request_types.contains(&"banChatMember".to_string()), "{:?}", facts.primary_request_types);
        assert!(!facts.primary_request_types.contains(&"messageSenderChat".to_string()), "nested payload construction must not be primary: {:?}", facts.primary_request_types);
        assert!(facts.primary_request_types.contains(&"inputMessageText".to_string()), "{:?}", facts.primary_request_types);
        assert!(!facts.primary_request_types.contains(&"formattedText".to_string()), "undispatched construction must not be primary: {:?}", facts.primary_request_types);
        // Direct construction banChatMember(chat_id_var, true):
        // root DeclRef traces via var binding. The nested-payload
        // construction (messageSenderChat inside) traces to None.
        let traced = facts.primary_constructions.iter().find(|c| c.fields.first().and_then(|f| f.as_deref()) == Some("chat_id")).expect("direct banChatMember construction with traced chat_id");
        assert_eq!(traced.fields.first().and_then(|f| f.as_deref()), Some("chat_id"), "positional trace: {:?}", traced.fields);
        assert!(facts.primary_constructions.iter().filter(|c| c.ctor == "banChatMember").any(|c| c.fields.first() == Some(&None)), "nested-payload construction must trace None: {:?}", facts.primary_constructions);
        let sg = facts.primary_constructions.iter().find(|c| c.ctor == "setSupergroupStickerSet").expect("setSupergroupStickerSet construction");
        assert_eq!(sg.fields.first().and_then(|f| f.as_deref()), Some("chat_id"), "supergroup_id member must trace to chat_id: {:?}", sg.fields);
        let loc = facts.primary_constructions.iter().find(|c| c.ctor == "location").expect("location construction");
        assert_eq!(loc.fields.first().and_then(|f| f.as_deref()), Some("chat_id"), "CXXConstruct len-2 peel must reach the var: {:?}", loc.fields);
        // General scan also records the nested payload construction
        // itself (depth-2 source), traced root-only.
        let nested = facts.primary_constructions.iter().find(|c| c.ctor == "messageSenderChat").expect("nested construction recorded");
        assert_eq!(nested.fields.first().and_then(|f| f.as_deref()), Some("chat_id"), "nested trace: {:?}", nested.fields);
    }

    #[test]
    fn gate_fields_from_var_binding_and_inline_arg() {
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "ParmVarDecl", "name": "q_unused"},
            {"kind": "CompoundStmt", "inner": [
                // auto chat_id = query->arg("chat_id"); check_chat(chat_id, ...)
                {"kind": "DeclStmt", "inner": [
                    {"kind": "VarDecl", "name": "chat_id", "inner": [
                        call("arg", vec![strlit("chat_id")])
                    ]}
                ]},
                call("check_chat", vec![declref("chat_id"), declref("rights")]),
                // Inline: check_message(query->arg("from_chat_id"), ...)
                call("check_message", vec![call("arg", vec![strlit("from_chat_id")]), intlit("1")]),
                // Predeclared var assigned later: actor = query->arg("actor_chat_id")
                {"kind": "VarDecl", "name": "actor", "inner": []},
                {"kind": "BinaryOperator", "opcode": "=", "inner": [
                    declref("actor"),
                    call("arg", vec![strlit("actor_chat_id")])
                ]},
                call("check_chat_no_fail", vec![declref("actor"), declref("rights")]),
                // td::string assignment via operator=: sender = query->arg("sender_chat_id").str()
                {"kind": "VarDecl", "name": "sender", "inner": []},
                {"kind": "CXXOperatorCallExpr", "inner": [
                    {"kind": "ImplicitCastExpr", "inner": [{"kind": "DeclRefExpr", "referencedDecl": {"name": "operator="}}]},
                    declref("sender"),
                    call("str", vec![call("arg", vec![strlit("sender_chat_id")])])
                ]},
                call("check_chat_no_fail", vec![declref("sender"), declref("rights")]),
                // Unbound variable: no gate fact.
                call("check_chat", vec![declref("unbound_var"), declref("rights")])
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        assert!(facts.gate_fields.contains(&"chat_id".to_string()), "{:?}", facts.gate_fields);
        assert!(facts.gate_fields.contains(&"from_chat_id".to_string()), "{:?}", facts.gate_fields);
        assert!(facts.gate_fields.contains(&"actor_chat_id".to_string()), "assignment binding must gate: {:?}", facts.gate_fields);
        assert!(facts.gate_fields.contains(&"sender_chat_id".to_string()), "operator= assignment binding must gate: {:?}", facts.gate_fields);
        assert_eq!(facts.gate_fields.len(), 4, "unbound var must not gate: {:?}", facts.gate_fields);
    }

    #[test]
    fn converted_fields_from_to_integer_and_tryresult() {
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "CompoundStmt", "inner": [
                // auto query_id = td::to_integer<int64>(query->arg("chat_join_request_query_id"));
                {"kind": "DeclStmt", "inner": [
                    {"kind": "VarDecl", "name": "query_id", "inner": [
                        call("to_integer", vec![call("arg", vec![strlit("chat_join_request_query_id")])])
                    ]}
                ]},
                // TRY_RESULT(photo, get_input_chat_photo(query.get()));
                {"kind": "DeclStmt", "inner": [
                    {"kind": "VarDecl", "name": "photo", "inner": [
                        call("get_input_chat_photo", vec![declref("query")])
                    ]}
                ]},
                // Bare var passthrough to to_integer: bound var from arg().
                {"kind": "DeclStmt", "inner": [
                    {"kind": "VarDecl", "name": "qid2", "inner": [call("arg", vec![strlit("guest_query_id")])]}
                ]},
                call("to_integer_safe", vec![declref("qid2")])
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        assert!(facts.converted_fields.contains(&"chat_join_request_query_id".to_string()), "{:?}", facts.converted_fields);
        assert!(facts.converted_fields.contains(&"photo".to_string()), "{:?}", facts.converted_fields);
        assert!(facts.converted_fields.contains(&"guest_query_id".to_string()), "{:?}", facts.converted_fields);
    }

    #[test]
    fn construction_guards_from_ifstmt_conditions() {
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "CompoundStmt", "inner": [
                {"kind": "DeclStmt", "inner": [
                    {"kind": "VarDecl", "name": "live_period", "inner": [call("arg", vec![strlit("live_period")])]}
                ]},
                {"kind": "IfStmt", "inner": [
                    {"kind": "BinaryOperator", "opcode": "!=", "inner": [declref("live_period"), intlit("0")]},
                    {"kind": "CompoundStmt", "inner": [
                        call("send_request", vec![
                            json!({"kind": "CallExpr", "type": {"qualType": "td::object_ptr<td::td_api::inputMessageLiveLocation>"}, "inner": [
                                {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                                declref("live_period")
                            ]}),
                            declref("cb")
                        ])
                    ]},
                    {"kind": "CompoundStmt", "inner": [
                        call("send_request", vec![
                            json!({"kind": "CallExpr", "type": {"qualType": "td::object_ptr<td::td_api::inputMessageLocation>"}, "inner": [
                                {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                                declref("other")
                            ]}),
                            declref("cb")
                        ])
                    ]}
                ]}
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        let live = facts.primary_constructions.iter().find(|c| c.ctor == "inputMessageLiveLocation").expect("live construction");
        assert!(live.guards.contains(&"live_period".to_string()), "then-branch guards: {:?}", live.guards);
        let plain = facts.primary_constructions.iter().find(|c| c.ctor == "inputMessageLocation").expect("plain construction");
        assert!(plain.guards.is_empty(), "else-branch has no positive guard: {:?}", plain.guards);
    }

    #[test]
    fn empty_string_literal_never_mints_proven_independent() {
        // arg("") must never produce the ProvenIndependent
        // sentinel Some("") in construction fields (review A
        // execution probes: .str() branch, inline arg, and
        // to_double recursion all minted it pre-fix).
        let send = |ctor: &str, arg: Value| {
            call("send_request", vec![
                json!({"kind": "CallExpr", "type": {"qualType": format!("td::object_ptr<td::td_api::{ctor}>")}, "inner": [
                    {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                    arg
                ]}),
                declref("cb")
            ])
        };
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "ParmVarDecl", "name": "query", "type": {"qualType": "Query *"}},
            {"kind": "CompoundStmt", "inner": [
                // v bound via arg("") empty literal
                {"kind": "DeclStmt", "inner": [
                    {"kind": "VarDecl", "name": "v", "inner": [
                        call("arg", vec![declref("query"), strlit("")])
                    ]}
                ]},
                // inline arg("")
                send("getSentinelInline", call("arg", vec![declref("query"), strlit("")])),
                // to_double(arg(""))
                send("getSentinelDouble", call("to_double", vec![call("arg", vec![declref("query"), strlit("")])])),
                // .str() on the empty-bound var
                send("getSentinelStr", call("str", vec![declref("v")])),
                // control: literal 1 stays ProvenIndependent
                send("getSentinelLit", intlit("1"))
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        let field = |ctor: &str| facts.primary_constructions.iter().find(|c| c.ctor == ctor)
            .map(|c| c.fields.first().cloned()).unwrap_or_else(|| panic!("missing {ctor}"));
        assert_eq!(field("getSentinelInline"), Some(None), "inline arg(\"\") must stay Unknown");
        assert_eq!(field("getSentinelDouble"), Some(None), "to_double(arg(\"\")) must stay Unknown");
        assert_eq!(field("getSentinelStr"), Some(None), ".str() on empty-bound var must stay Unknown");
        assert_eq!(field("getSentinelLit"), Some(Some("".to_string())), "integer literal stays ProvenIndependent");
        // Gate inline path: check_chat(query->arg("")) must not
        // mint "" into gate_fields/converted_fields (raw str_lit
        // search bypassed the arg_literal wrapper pre-fix).
        let gate_fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_y", "inner": [
            {"kind": "ParmVarDecl", "name": "query", "type": {"qualType": "Query *"}},
            {"kind": "CompoundStmt", "inner": [
                call("check_chat", vec![call("arg", vec![declref("query"), strlit("")]), declref("rights")]),
                call("check_message", vec![call("arg", vec![declref("query"), strlit("from_chat_id")]), intlit("1")])
            ]}
        ]})];
        let gfacts = handler_facts_from_objs(&gate_fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        assert!(!gfacts.gate_fields.iter().any(|f| f.is_empty()), "empty literal leaked into gate_fields: {:?}", gfacts.gate_fields);
        assert!(!gfacts.converted_fields.iter().any(|f| f.is_empty()), "empty literal leaked into converted_fields: {:?}", gfacts.converted_fields);
        assert!(gfacts.gate_fields.iter().any(|f| f == "from_chat_id"), "control gate fact missing: {:?}", gfacts.gate_fields);
        assert!(gfacts.reads.iter().all(|r| !r.field.is_empty()), "empty literal leaked into arg_reads");
    }

    #[test]
    fn dispatch_edges_link_ctor_to_callback_class() {
        // send_request(make_object<getChat>(...), new TdOnGetChatCallback(...))
        // must record a dispatch edge binding ctor to callback class
        // at the same call site (S1.5 foundation).
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "ParmVarDecl", "name": "query", "type": {"qualType": "Query *"}},
            {"kind": "CompoundStmt", "inner": [
                call("send_request", vec![
                    json!({"kind": "CallExpr", "type": {"qualType": "td::object_ptr<td::td_api::getChat>"}, "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                        declref("chat_id_var")
                    ]}),
                    json!({"kind": "CXXConstructExpr", "type": {"qualType": "telegram_bot_api::TdOnGetChatCallback"}, "inner": [declref("query")]})
                ]),
                // No callback argument: no edge.
                call("send_request", vec![
                    json!({"kind": "CallExpr", "type": {"qualType": "td::object_ptr<td::td_api::getMe>"}, "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}}
                    ]}),
                    declref("cb")
                ])
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        assert_eq!(facts.dispatch_edges.len(), 1, "exactly one dispatch edge expected: {:?}", facts.dispatch_edges.len());
        let e = &facts.dispatch_edges[0];
        assert_eq!(e.ctor, "getChat");
        assert_eq!(e.callback, "TdOnGetChatCallback");
        assert_eq!(e.origin, "");
    }

    #[test]
    fn member_census_assignment_aware_origins() {
        // S1.4: member reads resolve only through dump-local
        // assignment census: literal stores prove independence,
        // arg stores forward, mixed/no stores stay Unknown.
        let member = |name: &str| {
            json!({"kind": "MemberExpr", "name": name, "inner": [{"kind": "CXXThisExpr"}]})
        };
        let store = |name: &str, rhs: Value| {
            json!({"kind": "BinaryOperator", "opcode": "=", "inner": [member(name), rhs]})
        };
        let send = |ctor: &str, arg: Value| {
            call("send_request", vec![
                json!({"kind": "CallExpr", "type": {"qualType": format!("td::object_ptr<td::td_api::{ctor}>")}, "inner": [
                    {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                    arg
                ]}),
                declref("cb")
            ])
        };
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "ParmVarDecl", "name": "query", "type": {"qualType": "Query *"}},
            {"kind": "CompoundStmt", "inner": [
                store("lit_field_", intlit("7")),
                store("arg_field_", call("arg", vec![declref("query"), strlit("url")])),
                store("mixed_field_", intlit("1")),
                store("mixed_field_", call("arg", vec![declref("query"), strlit("url")])),
                send("getLitField", member("lit_field_")),
                send("getArgField", member("arg_field_")),
                send("getMixedField", member("mixed_field_")),
                send("getNoStoreField", member("nostore_field_"))
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        let field = |ctor: &str| facts.primary_constructions.iter().find(|c| c.ctor == ctor)
            .map(|c| c.fields.first().cloned()).unwrap_or_else(|| panic!("missing {ctor}"));
        assert_eq!(field("getLitField"), Some(Some("".to_string())), "all-literal stores prove independence");
        assert_eq!(field("getArgField"), Some(Some("url".to_string())), "arg store forwards the documented arg");
        assert_eq!(field("getMixedField"), Some(None), "mixed stores stay Unknown");
        assert_eq!(field("getNoStoreField"), Some(None), "no in-dump store stays Unknown");
        // Receiver identity: a literal store to ANOTHER object's
        // same-name member must not prove this-> member.
        let other_member = |name: &str| {
            json!({"kind": "MemberExpr", "name": name, "inner": [declref("other_obj")]})
        };
        let fixture2 = vec![json!({"kind": "CXXMethodDecl", "name": "process_y", "inner": [
            {"kind": "ParmVarDecl", "name": "query", "type": {"qualType": "Query *"}},
            {"kind": "CompoundStmt", "inner": [
                json!({"kind": "BinaryOperator", "opcode": "=", "inner": [other_member("recv_lit_"), intlit("7")]}),
                json!({"kind": "BinaryOperator", "opcode": "+=", "inner": [member("comp_"), call("arg", vec![declref("query"), strlit("url")])]}),
                store("comp_", intlit("1")),
                json!({"kind": "IfStmt", "inner": [
                    call("arg", vec![declref("query"), strlit("flag")]),
                    json!({"kind": "CompoundStmt", "inner": [store("cond_", intlit("3"))]})
                ]}),
                json!({"kind": "BinaryOperator", "opcode": "&&", "inner": [
                    call("arg", vec![declref("query"), strlit("flag")]),
                    store("sc_and_", intlit("3"))
                ]}),
                json!({"kind": "BinaryOperator", "opcode": "||", "inner": [
                    call("arg", vec![declref("query"), strlit("flag")]),
                    store("sc_or_", intlit("4"))
                ]}),
                json!({"kind": "BinaryConditionalOperator", "inner": [
                    call("arg", vec![declref("query"), strlit("flag")]),
                    store("sc_gnu_", intlit("5"))
                ]}),
                send("getRecvLit", member("recv_lit_")),
                send("getComp", member("comp_")),
                send("getCond", member("cond_")),
                send("getScAnd", member("sc_and_")),
                send("getScOr", member("sc_or_")),
                send("getScGnu", member("sc_gnu_"))
            ]}
        ]})];
        let facts2 = handler_facts_from_objs(&fixture2, &HashMap::new(), &BTreeMap::new(), &|_| None);
        let field2 = |ctor: &str| facts2.primary_constructions.iter().find(|c| c.ctor == ctor)
            .map(|c| c.fields.first().cloned()).unwrap_or_else(|| panic!("missing {ctor}"));
        assert_eq!(field2("getRecvLit"), Some(None), "other-receiver store must not prove this member");
        assert_eq!(field2("getComp"), Some(None), "compound-assignment store poisons the census");
        assert_eq!(field2("getCond"), Some(None), "conditional-only store poisons the census");
        assert_eq!(field2("getScAnd"), Some(None), "short-circuit && RHS store is conditional");
        assert_eq!(field2("getScOr"), Some(None), "short-circuit || RHS store is conditional");
        assert_eq!(field2("getScGnu"), Some(None), "GNU ?: branch store is conditional");
        // Order: a store AFTER the read cannot prove its value;
        // nested receiver paths are not direct this members.
        let nested = |outer: &str, leaf: &str| {
            json!({"kind": "MemberExpr", "name": leaf, "inner": [
                {"kind": "MemberExpr", "name": outer, "inner": [{"kind": "CXXThisExpr"}]}]})
        };
        let fixture3 = vec![json!({"kind": "CXXMethodDecl", "name": "process_z", "inner": [
            {"kind": "ParmVarDecl", "name": "query", "type": {"qualType": "Query *"}},
            {"kind": "CompoundStmt", "inner": [
                send("getOrderLit", member("ord_lit_")),
                store("ord_lit_", intlit("5")),
                send("getOrderArg", member("ord_arg_")),
                store("ord_arg_", call("arg", vec![declref("query"), strlit("url")])),
                json!({"kind": "BinaryOperator", "opcode": "=", "inner": [nested("sub_", "nested_"), intlit("7")]}),
                send("getNested", member("nested_")),
                store("ord_ok_", intlit("9")),
                send("getOrderOk", member("ord_ok_"))
            ]}
        ]})];
        let facts3 = handler_facts_from_objs(&fixture3, &HashMap::new(), &BTreeMap::new(), &|_| None);
        let field3 = |ctor: &str| facts3.primary_constructions.iter().find(|c| c.ctor == ctor)
            .map(|c| c.fields.first().cloned()).unwrap_or_else(|| panic!("missing {ctor}"));
        assert_eq!(field3("getOrderLit"), Some(None), "store after read cannot prove independence");
        assert_eq!(field3("getOrderArg"), Some(None), "store after read cannot prove forwarding");
        assert_eq!(field3("getNested"), Some(None), "nested receiver path is not a direct this member");
        assert_eq!(field3("getOrderOk"), Some(Some("".to_string())), "store before read still proves");
    }

    #[test]
    fn member_trace_business_connection_and_literal_precedence() {
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "ParmVarDecl", "name": "business_connection", "type": {"qualType": "const BusinessConnection *"}},
            {"kind": "CompoundStmt", "inner": [
                // uid bound via explicit literal: get_user_id(query, "chat_id")
                // must bind chat_id (literal wins over convention).
                {"kind": "DeclStmt", "inner": [
                    {"kind": "VarDecl", "name": "uid", "inner": [
                        call("get_user_id", vec![declref("query"), strlit("chat_id")])
                    ]}
                ]},
                call("send_request", vec![
                    json!({"kind": "CallExpr", "type": {"qualType": "td::object_ptr<td::td_api::getBusinessConnection>"}, "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                        {"kind": "MemberExpr", "name": "id_", "inner": [declref("business_connection")]}
                    ]}),
                    declref("cb")
                ]),
                call("send_request", vec![
                    json!({"kind": "CallExpr", "type": {"qualType": "td::object_ptr<td::td_api::getMenuButton>"}, "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"name": "make_object"}},
                        declref("uid")
                    ]}),
                    declref("cb")
                ])
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        let bc = facts.primary_constructions.iter().find(|c| c.ctor == "getBusinessConnection").expect("getBusinessConnection construction");
        assert_eq!(bc.fields.first().and_then(|f| f.as_deref()), Some("business_connection_id"), "business_connection->id_ trace: {:?}", bc.fields);
        let menu = facts.primary_constructions.iter().find(|c| c.ctor == "getMenuButton").expect("getMenuButton construction");
        assert_eq!(menu.fields.first().and_then(|f| f.as_deref()), Some("chat_id"), "explicit literal must win over convention: {:?}", menu.fields);
    }

    #[test]
    fn full_mode_serializers_from_bool_true_construction() {
        let fixture = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "CompoundStmt", "inner": [
                // JsonChat(chat_id, client, true, pinned) - full mode.
                {"kind": "CXXConstructExpr", "type": {"qualType": "JsonChat"}, "inner": [
                    declref("chat_id"),
                    {"kind": "CXXBoolLiteralExpr", "value": true}
                ]},
                // Same serializer, mode false: not full-mode evidence.
                {"kind": "CXXConstructExpr", "type": {"qualType": "JsonChat"}, "inner": [
                    declref("chat_id"),
                    {"kind": "CXXBoolLiteralExpr", "value": false}
                ]}
            ]}
        ]})];
        let facts = handler_facts_from_objs(&fixture, &HashMap::new(), &BTreeMap::new(), &|_| None);
        assert_eq!(facts.full_mode_serializers, vec!["JsonChat".to_string()], "{:?}", facts.full_mode_serializers);
    }

    #[test]
    fn minimizer_shrinks_failing_fixture() {
        let helpers: HashMap<String, String> =
            HashMap::from([("get_integer_arg".into(), "clamp".into())]);
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let pred = |v: &Value| {
            let arr = vec![v.clone()];
            let facts = handler_facts_from_objs(&arr, &helpers, &consts, &|_| None);
            facts.reads.iter().any(|f| f.field == "limit")
        };
        // Padded fixture: real clamp call buried in filler statements.
        let mut padding: Vec<Value> = (0..24)
            .map(|i| json!({"kind": "DeclRefExpr", "referencedDecl": {"name": format!("pad{i}")}}))
            .collect();
        let limit_call = call("get_integer_arg", vec![declref("query"), strlit("limit"), intlit("100"), intlit("1"), intlit("50")]);
        padding.push(limit_call);
        let mut fixture = json!({"kind": "CXXMethodDecl", "name": "process_padded", "inner": [
            {"kind": "CompoundStmt", "inner": padding}
        ]});
        assert!(pred(&fixture));
        let before = count_nodes(&fixture);
        minimize_value(&mut fixture, &pred);
        assert!(pred(&fixture), "minimized fixture must still exhibit the read");
        let after = count_nodes(&fixture);
        assert!(after * 2 < before, "minimizer must shrink substantially: {before} -> {after}");
    }

    #[test]
    fn overload_groups_split_by_first_param_family() {
        fn decl_with_body(param_types: &[&str]) -> Value {
            let mut inner: Vec<Value> = param_types
                .iter()
                .map(|qt| json!({"kind": "ParmVarDecl", "name": "p", "type": {"qualType": qt}}))
                .collect();
            inner.push(json!({"kind": "CompoundStmt", "inner": []}));
            json!({"kind": "CXXMethodDecl", "name": "get_input_thing", "inner": inner})
        }
        let objs = vec![
            decl_with_body(&["const Query *"]),
            decl_with_body(&["td::JsonValue &&"]),
            decl_with_body(&["const Query *"]), // same sig: same group
            json!({"kind": "CXXMethodDecl", "name": "get_input_thing", "inner": [
                {"kind": "ParmVarDecl", "name": "p", "type": {"qualType": "const Query *"}}
            ]}), // declaration without body: excluded
            json!({"kind": "CXXMethodDecl", "name": "other", "inner": [
                {"kind": "ParmVarDecl", "name": "p", "type": {"qualType": "const Query *"}},
                {"kind": "CompoundStmt", "inner": []}
            ]}),
        ];
        let groups = overload_groups(&objs);
        assert_eq!(groups.len(), 3, "query/jsonvalue overloads + sibling split: {:?}", groups.iter().map(|(k, d)| (k.clone(), d.len())).collect::<Vec<_>>());
        let mine: Vec<&((String, String, String), Vec<Value>)> = groups.iter().filter(|((n, _, _), _)| n == "get_input_thing").collect();
        assert_eq!(mine.len(), 2, "sibling decls grouped under their own names");
        let fams: Vec<&str> = mine.iter().map(|((_n, f, _), _)| f.as_str()).collect();
        assert!(fams.contains(&"query") && fams.contains(&"jsonvalue"), "families: {fams:?}");
        let query_group = mine.iter().find(|((_n, f, _), _)| f == "query").expect("query group");
        assert_eq!(query_group.1.len(), 2, "identical sigs dedupe into one group");
        assert!(groups.iter().any(|((n, _, _), _)| n == "other"), "sibling name present in groups");
    }

    #[test]
    fn overload_selection_tiers_exact_prefix_family() {
        let keys: Vec<OverloadKey> = vec![
            ("get_paid_media_sig".into(), "query".into(), "Query*+Slice".into()),       // 0 named: Slice overload
            ("get_paid_media_sig".into(), "query".into(), "Query*+td::JsonValue".into()), // 1 named: JsonValue overload
            ("get_paid_media_sig".into(), "query".into(), "Query*".into()),            // 2 named: 1-arg overload
            ("sibling_fn".into(), "other".into(), "int64".into()),                        // 3 sibling: always merged
        ];
        let site = |ts: &str, fams: &str, fam: &str| (ts.to_string(), fams.to_string(), fam.to_string());
        // Exact typesig narrows to the JsonValue overload + sibling.
        let no_inner: Vec<Vec<(String, String, String)>> = vec![Vec::new(); keys.len()];
        let sel = select_overload_indices(&keys, "get_paid_media_sig", &[site("Query*+td::JsonValue", "query+jsonvalue", "query")], &no_inner);
        assert_eq!(sel, vec![1, 3], "exact typesig tier: {sel:?}");
        // No exact match: family-prefix (defaulted trailing args
        // omitted at the callsite) selects the 1-arg overload.
        let sel = select_overload_indices(&keys, "get_paid_media_sig", &[site("Query*", "query", "query")], &no_inner);
        assert_eq!(sel, vec![2, 3], "family-prefix tier: {sel:?}");
        // Unknown arg0 family and no typesig: named overloads all
        // merge (previous family-only fallback), sibling included.
        let sel = select_overload_indices(&keys, "get_paid_media_sig", &[site("double", "other", "other")], &no_inner);
        assert_eq!(sel, vec![0, 1, 2, 3], "fallback merges all named: {sel:?}");
        // Two callsites exercising both overloads merge both.
        let sel = select_overload_indices(&keys, "get_paid_media_sig", &[
            site("Query*+Slice", "query+slice", "query"),
            site("Query*+td::JsonValue", "query+jsonvalue", "query"),
        ], &no_inner);
        assert_eq!(sel, vec![0, 1, 3], "multi-callsite exact tier: {sel:?}");
        // Partial exact coverage (second site shape unmatched
        // exactly, e.g. remove_reference-wrapped) falls through
        // to the family-prefix tier instead of narrowing to
        // only the exactly-matched overload.
        let sel = select_overload_indices(&keys, "get_paid_media_sig", &[
            site("Query*+td::JsonValue", "query+jsonvalue", "query"),
            site("typenamestd::remove_reference<td::Slice>::type", "slice", "slice"),
        ], &no_inner);
        assert!(sel.contains(&1), "prefix tier keeps exact-matched overload: {sel:?}");
        // Self-delegation closure: selected overload 1 delegates
        // to sibling overload 0 via its own call site.
        let mut inner = no_inner.clone();
        inner[1] = vec![site("Query*+Slice", "query+slice", "query")];
        let sel = select_overload_indices(&keys, "get_paid_media_sig", &[site("Query*+td::JsonValue", "query+jsonvalue", "query")], &inner);
        assert_eq!(sel, vec![0, 1, 3], "self-delegation closure pulls sibling: {sel:?}");
    }

    #[test]
    fn same_arity_overloads_resolve_by_first_param_family() {
        let parm_typed = |n: &str, ty: &str| {
            json!({"kind": "ParmVarDecl", "name": n, "type": {"qualType": ty}})
        };
        let decl_q = json!({"kind": "CXXMethodDecl", "name": "get_thing2", "inner": [
            parm_typed("query", "const telegram_bot_api::Query *"), parm_typed("name", "td::Slice"),
            {"kind": "CompoundStmt", "inner": [call("clamp", vec![declref("value")])]}
        ]});
        let decl_j = json!({"kind": "CXXMethodDecl", "name": "get_thing2", "inner": [
            parm_typed("value", "td::JsonValue &&"), parm_typed("name", "td::Slice"),
            {"kind": "CompoundStmt", "inner": [
                json!({"kind": "MemberExpr", "name": "empty", "inner": []}),
                call("Error", vec![intlit("400")])
            ]}
        ]});
        let facts = classify_from_objs(&[decl_q, decl_j], "get_thing2");
        assert_eq!(kind_of(&facts, "get_thing2/2:query"), "clamp");
        assert_eq!(kind_of(&facts, "get_thing2/2:jsonvalue"), "reject-if-empty");
        let helpers: HashMap<String, String> =
            facts.iter().map(|f| (f.name.clone(), f.kind.clone())).collect();
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let typed_declref = |name: &str, ty: &str| {
            json!({"kind": "DeclRefExpr", "referencedDecl": {"name": name}, "type": {"qualType": ty}})
        };
        let handler = vec![json!({"kind": "CXXMethodDecl", "name": "process_x", "inner": [
            {"kind": "CompoundStmt", "inner": [
                call("get_thing2", vec![typed_declref("query", "telegram_bot_api::Query *"), strlit("a")]),
                call("get_thing2", vec![typed_declref("value", "td::JsonValue"), strlit("b"), declref("query")])
            ]}
        ]})];
        // Second form intentionally wrong arity for jsonvalue (3 args):
        // resolution must fall back by prefix only when arity matches.
        let hf = handler_facts_from_objs(&handler, &helpers, &consts, &|_| None);
        let ra = hf.reads.iter().find(|f| f.field == "a").expect("query-family read");
        assert_eq!(ra.helper, "get_thing2/2:query");
    }

    #[test]
    fn same_arity_same_family_overloads_resolve_by_typesig() {
        // Both overloads: (Query*, X). Differ only in 2nd param type
        // (JsonValue&& vs Slice) — the get_input_checklist shape.
        let parm_typed = |n: &str, ty: &str| {
            json!({"kind": "ParmVarDecl", "name": n, "type": {"qualType": ty}})
        };
        let decl_j = json!({"kind": "CXXMethodDecl", "name": "get_thing3", "inner": [
            parm_typed("query", "const telegram_bot_api::Query *"), parm_typed("v", "td::JsonValue &&"),
            {"kind": "CompoundStmt", "inner": [
                json!({"kind": "MemberExpr", "name": "empty", "inner": []}),
                call("Error", vec![intlit("400")])
            ]}
        ]});
        let decl_s = json!({"kind": "CXXMethodDecl", "name": "get_thing3", "inner": [
            parm_typed("query", "const telegram_bot_api::Query *"), parm_typed("name", "td::Slice"),
            {"kind": "CompoundStmt", "inner": [call("clamp", vec![declref("value")])]}
        ]});
        let facts = classify_from_objs(&[decl_j, decl_s], "get_thing3");
        assert_eq!(
            kind_of(&facts, "get_thing3/2:query:telegram_bot_api::Query*+td::JsonValue"),
            "reject-if-empty"
        );
        assert_eq!(
            kind_of(&facts, "get_thing3/2:query:telegram_bot_api::Query*+td::Slice"),
            "clamp"
        );
        let helpers: HashMap<String, String> =
            facts.iter().map(|f| (f.name.clone(), f.kind.clone())).collect();
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        // Arg nodes carry the target-type qualType (as ImplicitCastExpr
        // does in real dumps) and embed the field string literal.
        let typed_arg = |name: &str, ty: &str, field: &str| {
            json!({"kind": "ImplicitCastExpr", "type": {"qualType": ty}, "inner": [
                {"kind": "DeclRefExpr", "referencedDecl": {"name": name}},
                strlit(field)
            ]})
        };
        let qarg = |field: &str| {
            json!({"kind": "DeclRefExpr", "referencedDecl": {"name": "query"},
                   "type": {"qualType": "const telegram_bot_api::Query *"},
                   "inner": [strlit(field)]})
        };
        let handler = vec![json!({"kind": "CXXMethodDecl", "name": "process_y", "inner": [
            {"kind": "CompoundStmt", "inner": [
                call("get_thing3", vec![
                    json!({"kind": "DeclRefExpr", "referencedDecl": {"name": "query"},
                           "type": {"qualType": "const telegram_bot_api::Query *"}}),
                    typed_arg("item", "td::JsonValue", "jfield")
                ]),
                call("get_thing3", vec![
                    qarg("sfield"),
                    typed_arg("nm", "td::Slice", "sfield")
                ])
            ]}
        ]})];
        let hf = handler_facts_from_objs(&handler, &helpers, &consts, &|_| None);
        let rj = hf.reads.iter().find(|f| f.field == "jfield").expect("jsonvalue-overload read");
        let rs = hf.reads.iter().find(|f| f.field == "sfield").expect("slice-overload read");
        assert_eq!(rj.helper, "get_thing3/2:query:telegram_bot_api::Query*+td::JsonValue");
        assert_eq!(rs.helper, "get_thing3/2:query:telegram_bot_api::Query*+td::Slice");
    }

    #[test]
    fn line_at_prefers_expansion_loc() {
        let ctx = Ctx {
            root: PathBuf::new(),
            dump_dir: PathBuf::new(),
            entry_dir: String::new(),
            entry_args: vec![],
            refresh: false,
            line_starts: vec![0, 100, 200, 300],
            client_methods: BTreeSet::new(),
        };
        let node = json!({"kind": "CallExpr", "range": {
            "begin": {"col": 5, "line": 15, "offset": 100},
            "expansionLoc": {"begin": {"line": 93, "offset": 250}}
        }});
        assert_eq!(ctx.line_at(&node), Some(93));
        let node2 = json!({"kind": "CallExpr", "range": {"begin": {"offset": 250}}});
        assert_eq!(ctx.line_at(&node2), Some(3));
    }

    #[test]
    fn classify_error_only_body_is_reject_not_reject_if_empty() {
        let body = vec![json!({"kind": "CXXMethodDecl", "name": "get_something", "inner": [
            {"kind": "CompoundStmt", "inner": [call("Error", vec![intlit("400")])]}
        ]})];
        assert_eq!(kind_of(&classify_from_objs(&body, "get_something"), "get_something"), "reject");
    }

    #[test]
    fn negative_default_literal_keeps_sign_and_nonquery_first_arg_drops_read() {
        let neg = json!({"kind": "UnaryOperator", "opcode": "-", "inner": [intlit("1")]});
        let handler = vec![json!({"kind": "CXXMethodDecl", "name": "process_neg", "inner": [
            {"kind": "CompoundStmt", "inner": [
                call("get_integer_arg", vec![declref("query"), strlit("position"), neg.clone(), intlit("0"), intlit("9")]),
                call("get_integer_arg", vec![declref("x"), strlit("skipped"), intlit("5"), intlit("0"), intlit("9")])
            ]}
        ]})];
        let helpers: HashMap<String, String> = HashMap::from([("get_integer_arg".into(), "clamp".into())]);
        let consts: BTreeMap<String, i64> = BTreeMap::new();
        let facts = handler_facts_from_objs(&handler, &helpers, &consts, &|_| None);
        let pos = facts.reads.iter().find(|f| f.field == "position").expect("position read");
        assert!(pos.args.iter().any(|a| a == "int:-1"), "{:?}", pos.args);
        assert!(facts.reads.iter().all(|f| f.field != "skipped"), "non-query first arg must not become a read");
    }

    #[test]
    fn serializer_fields_from_synthetic_dump() {
        let object_write = |key: &str, value: Value| {
            json!({"kind": "CXXOperatorCallExpr", "inner": [
                {"kind": "ImplicitCastExpr", "inner": [
                    {"kind": "DeclRefExpr", "referencedDecl": {"name": "operator()"},
                     "type": {"qualType": "JsonObjectScope &(Slice, const long &)"}}
                ]},
                strlit(key), value
            ]})
        };
        let objs = vec![json!({"kind": "CXXRecordDecl", "name": "JsonFake", "inner": [
            {"kind": "CXXMethodDecl", "name": "store", "inner": [
                {"kind": "CompoundStmt", "inner": [
                    object_write("type", strlit("photo")),
                    {"kind": "IfStmt", "inner": [declref("cond"), object_write("id", declref("user_id"))]}
                ]}
            ]}
        ]})];
        let (fields, found, _kind) = serializer_fields_from_objs(&objs, "JsonFake", &|_| None);
        assert!(found);
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].key, "type");
        assert_eq!(fields[0].const_value.as_deref(), Some("photo"));
        assert!(fields[0].conditions.is_empty());
        assert_eq!(fields[1].key, "id");
        assert_eq!(fields[1].const_value, None);
        assert_eq!(fields[1].conditions.len(), 1);
    }
}
