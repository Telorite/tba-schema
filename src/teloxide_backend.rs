// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Teloxide production backend: lowers the shared resolved
//! `Contract` plus the teloxide compatibility profile
//! (`schema_overrides.json` facts and the `patch.rs` tables) into
//! teloxide's internal `Schema` model — the same model teloxide's
//! own generators consume. This module is the compatibility layer:
//! teloxide-specific choices (newtypes `UserId`/`Recipient`/…,
//! integer widths, `True` literal, `Url`/`DateTime` patches,
//! synthetic `*Inline` siblings, validation hooks, multipart
//! lists) live here and in the profile data, never in the shared
//! `Contract` (which stays target-neutral and lossless).
//!
//! The lowering deliberately reproduces teloxide's historical
//! `dom_base` choices where the profile has no override
//! (`or` → first alternative, unknown → `String`), because those
//! choices are load-bearing for byte-identical artifacts — but
//! unlike teloxide they are *reported* in the returned fallback
//! diagnostics instead of being silent.

use crate::contract::{Contract, DocLink, Field, ObjectKind, Ty};
use indexmap::IndexMap as HashMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// ---------- teloxide Schema model (ported from teloxide schema.rs) ----------

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Schema {
    pub api_version: ApiVersion,
    pub methods: Vec<Method>,
    pub tg_categories: HashMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ApiVersion {
    pub ver: String,
    pub date: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Method {
    pub names: (String, String, String),
    pub return_ty: Type,
    pub doc: Doc,
    pub tg_doc: String,
    pub tg_category: String,
    #[serde(default)]
    pub notes: Vec<Doc>,
    #[serde(default)]
    pub multipart: Vec<String>,
    #[serde(default)]
    pub validation: Option<String>,
    pub params: Vec<Param>,
    #[serde(default)]
    pub sibling: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Doc {
    pub md: String,
    #[serde(default)]
    pub md_links: HashMap<String, String>,
}

#[derive(Debug, Serialize, PartialEq, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Param {
    pub name: String,
    pub ty: Type,
    pub descr: Doc,
}

#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Type {
    True,
    u8,
    u16,
    u32,
    i32,
    u64,
    i64,
    f64,
    bool,
    String,
    Option(Box<Type>),
    ArrayOf(Box<Type>),
    RawTy(String),
    Url,
    DateTime,
}

impl std::fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Type::True => write!(f, "True"),
            Type::u8 => write!(f, "u8"),
            Type::u16 => write!(f, "u16"),
            Type::u32 => write!(f, "u32"),
            Type::i32 => write!(f, "i32"),
            Type::u64 => write!(f, "u64"),
            Type::i64 => write!(f, "i64"),
            Type::f64 => write!(f, "f64"),
            Type::bool => write!(f, "bool"),
            Type::String => write!(f, "String"),
            Type::Option(inner) => write!(f, "Option<{inner}>"),
            Type::ArrayOf(inner) => write!(f, "Vec<{inner}>"),
            Type::RawTy(raw) => f.write_str(raw),
            Type::Url => write!(f, "Url"),
            Type::DateTime => write!(f, "DateTime<Utc>"),
        }
    }
}

// ---------- convert.rs (ported verbatim) ----------

pub enum Convert {
    #[allow(dead_code)]
    Id(Type),
    Into(Type),
    Collect(Type),
}

pub fn convert_for(ty: &Type) -> Convert {
    match ty {
        ty @ Type::True
        | ty @ Type::u8
        | ty @ Type::u16
        | ty @ Type::u32
        | ty @ Type::i32
        | ty @ Type::u64
        | ty @ Type::i64
        | ty @ Type::f64
        | ty @ Type::bool => Convert::Id(ty.clone()),
        ty @ Type::String => Convert::Into(ty.clone()),
        Type::Option(inner) => convert_for(inner),
        Type::ArrayOf(ty) => Convert::Collect((**ty).clone()),
        Type::RawTy(s) => match s.as_str() {
            raw @ "Recipient" | raw @ "ChatId" | raw @ "TargetMessage" | raw @ "ReplyMarkup" => {
                Convert::Into(Type::RawTy(raw.to_owned()))
            }
            raw => Convert::Id(Type::RawTy(raw.to_owned())),
        },
        ty @ Type::Url => Convert::Id(ty.clone()),
        ty @ Type::DateTime => Convert::Into(ty.clone()),
    }
}

pub mod bot_full_info;
pub mod chat;
pub mod chat_full;
pub mod chat_member;
pub mod chat_permissions;
pub mod encrypted_passport;
pub mod external_reply;
pub mod file;
pub mod ik_button;
pub mod inaccessible;
pub mod input_media;
pub mod input_poll_option;
pub mod input_rich;
pub mod iq_button;
pub mod keyboard_button;
pub mod message;
pub mod message_entity;
pub mod message_id;
pub mod objects;
pub mod passport;
pub mod payloads;
pub mod poll;
pub mod poll_answer;
pub mod poll_type;
pub mod poll_type_enum;
pub mod reaction;
pub mod requester;
pub mod response_params;
pub mod rich;
pub mod segment_model;
pub mod sticker;
pub mod sticker_set;
mod timestamp_binding;

/// Project emitted Rust method/type artifacts to the current Jiff binding.
/// Historical profiles leave the artifact map untouched by not calling this.
pub fn project_timestamp_bindings(
    files: &mut BTreeMap<String, String>,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<(), String> {
    for (path, contents) in files {
        if let Some(projected) =
            timestamp_binding::project(contents).map_err(|error| format!("{path}: {error}"))?
        {
            *contents = reformat_with_layout(
                projected,
                rustfmt,
                rustfmt_toml,
                !path.starts_with("types/"),
            );
        }
    }
    Ok(())
}

pub mod transaction;
pub mod tree;
pub mod types_check;
pub mod unique_gift;
pub mod update;

// ---------- generation infra (ported from teloxide codegen.rs) ----------

/// Format generated code with the caller-selected rustfmt binary and
/// config path (teloxide's `reformat` semantics, xshell-free).
/// The caller pins both: byte-parity requires the same rustfmt
/// version and the same `rustfmt.toml` as teloxide CI.
pub fn reformat(text: String, rustfmt: &str, rustfmt_toml: &std::path::Path) -> String {
    reformat_with_layout(text, rustfmt, rustfmt_toml, true)
}

pub(crate) fn reformat_with_layout(
    text: String,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
    single_line_functions: bool,
) -> String {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let version = Command::new(rustfmt)
        .arg("--version")
        .output()
        .unwrap_or_else(|error| {
            panic!("Cannot run {rustfmt}: {error}. Set RUSTFMT to the formatter executable.")
        });
    let version = String::from_utf8_lossy(&version.stdout);
    assert!(
        version.contains("rustfmt"),
        "Expected rustfmt, got: {version}"
    );

    let mut command = Command::new(rustfmt);
    command.arg("--config-path").arg(rustfmt_toml);
    if single_line_functions {
        command.args(["--config", "fn_single_line=true"]);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("rustfmt failed to start: {error}"));
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap_or_else(|error| panic!("rustfmt failed: {error}"));
    let output = child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("rustfmt failed: {error}"));
    assert!(
        output.status.success(),
        "rustfmt failed with status {}",
        output.status
    );
    let mut stdout = String::from_utf8(output.stdout).expect("rustfmt output is UTF-8");
    if !stdout.ends_with('\n') {
        stdout.push('\n');
    }
    stdout
}

pub fn add_hidden_preamble(generator: &'static str, mut text: String) -> String {
    let preamble = format!("// Generated by `{generator}`, do not edit by hand.\n\n");
    text.insert_str(0, &preamble);
    text
}

pub fn add_preamble(generator: &'static str, mut text: String) -> String {
    let preamble = format!("//! Generated by `{generator}`, do not edit by hand.\n\n");
    text.insert_str(0, &preamble);
    text
}

/// Replace the marked block in `file` (teloxide `replace_block`
/// semantics over an in-memory text): exactly one START and one END
/// marker must exist, END after START.
pub fn replace_block_in_text(file: &str, title: &str, new: &str) -> String {
    let start = format!("// START BLOCK {title}\n");
    let end = format!("// END BLOCK {title}\n");
    let starts: Vec<usize> = file
        .match_indices(&start)
        .map(|(i, _)| i + start.len())
        .collect();
    let ends: Vec<usize> = file.match_indices(&end).map(|(i, _)| i).collect();
    let start_offset = match &*starts {
        [] => panic!("Couldn't find start of block {title}"),
        [offset] => *offset,
        [..] => panic!("multiple START BLOCK {title} markers"),
    };
    let end_offset = match &*ends {
        [] => panic!("Couldn't find end of block {title}"),
        [offset] => *offset,
        [..] => panic!("multiple END BLOCK {title} markers"),
    };
    if end_offset < start_offset {
        panic!("End of the {title} block is located before the start");
    }
    format!("{}{}{}", &file[..start_offset], new, &file[end_offset..])
}

/// Minimal prefix of `l` such that `r` doesn't start with the prefix
/// (teloxide generics naming).
#[track_caller]
pub fn min_prefix<'a>(l: &'a str, r: &str) -> &'a str {
    l.char_indices()
        .zip(r.chars())
        .find(|((_, l), r)| l != r)
        .map(|((i, _), _)| &l[..=i])
        .unwrap_or_else(|| panic!("there is no different prefix for {l} and {r}"))
}

/// Generate `src/payloads/setters.rs` contents (post-rustfmt).
pub fn generate_setters_contents(
    schema: &Schema,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> String {
    let mut contents = String::new();
    contents.push_str("#[doc(no_inline)] pub use crate::payloads::{");
    schema
        .methods
        .iter()
        .for_each(|m| contents.push_str(&format!("{}Setters as _,", m.names.1)));
    contents.push_str("};\n");
    reformat(
        add_hidden_preamble("codegen_setters_reexports", contents),
        rustfmt,
        rustfmt_toml,
    )
}

/// Generate the `payload_modules` block for `src/payloads.rs`:
/// splice into the existing file text, then reformat the whole file.
pub fn generate_payload_mods_contents(
    schema: &Schema,
    existing_payloads_rs: &str,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> String {
    let mut block = String::new();
    schema
        .methods
        .iter()
        .for_each(|m| block.push_str(&format!("mod {};\n", m.names.2)));
    block.push('\n');
    schema.methods.iter().for_each(|m| {
        block.push_str(&format!(
            "pub use {m}::{{{M}, {M}Setters}};\n",
            m = m.names.2,
            M = m.names.1
        ))
    });
    reformat(
        replace_block_in_text(
            existing_payloads_rs,
            "payload_modules",
            &add_hidden_preamble("codegen_payload_mods_and_reexports", block),
        ),
        rustfmt,
        rustfmt_toml,
    )
}

// ---------- compatibility profile (typed schema_overrides.json) ----------

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TeloxideProfile {
    #[serde(default, rename = "_provenance")]
    pub provenance: Option<serde_json::Value>,
    #[serde(default)]
    pub patch_ty: Vec<PatchTyEntry>,
    #[serde(default)]
    pub api_version: ProfileApiVersion,
    #[serde(default)]
    pub methods: BTreeMap<String, MethodOverride>,
    #[serde(default)]
    pub synthetic_methods: BTreeMap<String, SyntheticMethod>,
    #[serde(default)]
    pub destination_overrides: BTreeMap<String, DestinationOverride>,
    #[serde(default)]
    pub doc_link_deny_types: Vec<String>,
    #[serde(default)]
    pub doc_patch_link_keys: Vec<String>,
    #[serde(default)]
    pub tg_categories: HashMap<String, String>,
    /// Strict pin enforcement: param/return/synthetic/dest-add
    /// override types must have pin entries (production profiles
    /// parsed from pinned files set this; partial/unit contracts
    /// leave it off and get the generic relation check only).
    #[serde(default)]
    pub strict_pins: bool,
    /// BC-021-09: use a signed ChatId for SetGameScore in this profile.
    #[serde(default)]
    pub signed_game_score_chat_id: bool,
    /// Use the server int32 score representation in this profile.
    #[serde(default)]
    pub signed_game_score: bool,
    #[serde(default)]
    pub derive_inline_reply_markup: bool,
    /// Selects the corrected frozen IR for the documented numeric literal sets.
    #[serde(default)]
    pub complete_documented_literals: bool,
    /// Selects the documented ranges, sentinels and subscription domains
    /// in the newer frozen IR. Historical profiles remain unchanged.
    #[serde(default)]
    pub documented_numeric_domains: bool,
    /// The current neutral IR keeps qualified Boolean defaults in prose
    /// rather than declaring them universal. Archived profiles stay exact.
    #[serde(default)]
    pub scoped_bool_defaults: bool,
    /// Current Rust API binding for integer Unix timestamps. Archive profiles
    /// retain the old binding and the neutral contract is unchanged.
    #[serde(default)]
    pub jiff_timestamps: bool,
    // `_provenance` is documentation only. `patch_ty` is *not*
    // applied from the profile (applying both tables would
    // double-apply and panic on the from-type assertion); instead
    // `validate_profile_patch_ty` cross-checks it against the
    // hardcoded table in `patch_ty()` so edits to either side are
    // caught instead of silently diverging.
}

/// One `patch_ty` entry from the overrides file (method in camelCase).
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PatchTyEntry {
    pub method: String,
    pub param: String,
    pub from: Type,
    pub to: Type,
}

/// The hardcoded patch table `patch_ty()` applies, expressed in the
/// overrides file's own terms (camelCase method names).
fn expected_patch_ty() -> Vec<PatchTyEntry> {
    let e = |method: &str, param: &str, from: Type, to: Type| PatchTyEntry {
        method: method.to_string(),
        param: param.to_string(),
        from,
        to,
    };
    let opt = |t: Type| Type::Option(Box::new(t));
    vec![
        e("setWebhook", "url", Type::String, Type::Url),
        e(
            "answerCallbackQuery",
            "url",
            opt(Type::String),
            opt(Type::Url),
        ),
        e(
            "sendInvoice",
            "photo_url",
            opt(Type::String),
            opt(Type::Url),
        ),
        e(
            "sendPoll",
            "close_date",
            opt(Type::u64),
            opt(Type::DateTime),
        ),
        e(
            "banChatMember",
            "until_date",
            opt(Type::u64),
            opt(Type::DateTime),
        ),
        e(
            "kickChatMember",
            "until_date",
            opt(Type::u64),
            opt(Type::DateTime),
        ),
        e(
            "restrictChatMember",
            "until_date",
            opt(Type::u64),
            opt(Type::DateTime),
        ),
        e(
            "approveSuggestedPost",
            "send_date",
            opt(Type::u64),
            opt(Type::DateTime),
        ),
        e(
            "createChatInviteLink",
            "expire_date",
            opt(Type::i64),
            opt(Type::DateTime),
        ),
        e(
            "editChatInviteLink",
            "expire_date",
            opt(Type::i64),
            opt(Type::DateTime),
        ),
        e(
            "setUserEmojiStatus",
            "emoji_status_expiration_date",
            opt(Type::i64),
            opt(Type::DateTime),
        ),
    ]
}

fn validate_profile_patch_ty(profile: &TeloxideProfile) -> Result<(), String> {
    let mut want = expected_patch_ty();
    let mut got = profile.patch_ty.clone();
    let key = |e: &PatchTyEntry| (e.method.clone(), e.param.clone());
    want.sort_by_key(key);
    got.sort_by_key(key);
    if want != got {
        return Err(format!(
            "profile patch_ty diverges from hardcoded patch table: profile={got:?} hardcoded={want:?}"
        ));
    }
    Ok(())
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ProfileApiVersion {
    #[serde(default = "default_ver")]
    pub ver: String,
    #[serde(default)]
    pub date: String,
}

fn default_ver() -> String {
    "10.5".to_string()
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct MethodOverride {
    #[serde(default)]
    pub param_ty: BTreeMap<String, Type>,
    #[serde(default)]
    pub return_ty: Option<Type>,
    #[serde(default)]
    pub tg_category: Option<String>,
    #[serde(default)]
    pub tg_doc: Option<String>,
    #[serde(default)]
    pub multipart: Vec<String>,
    #[serde(default)]
    pub validation: Option<String>,
    #[serde(default)]
    pub sibling: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyntheticMethod {
    pub names: [String; 3],
    pub return_ty: Type,
    pub doc: Doc,
    #[serde(default)]
    pub tg_doc: String,
    #[serde(default)]
    pub tg_category: String,
    #[serde(default)]
    pub multipart: Vec<String>,
    #[serde(default)]
    pub validation: Option<String>,
    #[serde(default)]
    pub sibling: Option<String>,
    #[serde(default)]
    pub params: Vec<Param>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DestinationOverride {
    #[serde(default)]
    pub drop: Vec<String>,
    #[serde(default)]
    pub add: Vec<Param>,
}

pub fn parse_profile(text: &str) -> Result<TeloxideProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

// ---------- naming (teloxide rules, deliberately not tba's) ----------

fn to_pascal(camel: &str) -> String {
    let mut out = String::new();
    for (i, c) in camel.chars().enumerate() {
        if i == 0 {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn to_snake(camel: &str) -> String {
    let mut out = String::new();
    for (i, c) in camel.chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn to_uppercase(s: &str) -> String {
    let mut chars = s.chars();
    format!("{}{}", chars.next().unwrap().to_uppercase(), chars.as_str())
}

// ---------- doc reconstruction (ported doc_from) ----------

struct DocLinkContext {
    payloads: BTreeSet<String>,
    types: BTreeSet<String>,
    deny_types: BTreeSet<String>,
    keep_keys: BTreeSet<String>,
}

impl DocLinkContext {
    fn target_exists(&self, text: &str) -> bool {
        if self.keep_keys.contains(text) {
            return true;
        }
        if text.contains(&['-', '_', '.', ' '][..]) || text == "games" {
            return true;
        }
        if text == "unbanned" {
            return self.payloads.contains("UnbanChatMember");
        }
        let first_lowercase = text.chars().next().is_some_and(char::is_lowercase);
        if first_lowercase && text != "update" {
            let mut pascal = text.to_string();
            if let Some(f) = pascal.get_mut(0..1) {
                f.make_ascii_uppercase();
            }
            self.payloads.contains(&pascal)
        } else {
            self.types.contains(text) && !self.deny_types.contains(text)
        }
    }
}

fn doc2(md: String, md_links: BTreeMap<String, String>) -> Doc {
    Doc {
        md,
        md_links: md_links.into_iter().collect(),
    }
}

fn doc_from(description: &str, links: &[DocLink], ctx: &DocLinkContext) -> Doc {
    let mut md_links = BTreeMap::new();
    let mut md = description.to_string();
    let mut cursor = 0usize;
    for link in links {
        let text = &link.text;
        let href = &link.href;
        if text.is_empty() || !ctx.target_exists(text) {
            continue;
        }
        let absolute = if let Some(fragment) = href.strip_prefix('#') {
            format!("https://core.telegram.org/bots/api#{fragment}")
        } else {
            href.clone()
        };
        md_links.entry(text.clone()).or_insert(absolute);
        if md.contains(&format!("[{text}]")) {
            continue;
        }
        if let Some(pos) = md[cursor..].find(text.as_str()) {
            let start = cursor + pos;
            let wrapped = format!("[{text}]");
            md.replace_range(start..start + text.len(), &wrapped);
            cursor = start + wrapped.len();
        }
    }
    let md = md.replace('<', "&lt;");
    doc2(md, md_links)
}

// ---------- lowering: Contract + profile -> Schema ----------

fn dom_base(ty: &Ty, owner: &str, fallbacks: &mut Vec<String>) -> Type {
    match ty {
        Ty::Bool {
            const_value: Some(true),
            ..
        } => Type::True,
        Ty::Bool { .. } => Type::bool,
        Ty::Int { .. } => Type::i64,
        Ty::Str { .. } => Type::String,
        Ty::Float => Type::f64,
        Ty::Ref(name) => Type::RawTy(name.clone()),
        Ty::Array(inner) => Type::ArrayOf(Box::new(dom_base(inner, owner, fallbacks))),
        Ty::Or(items) => {
            // Teloxide compatibility behaviour, reported not silent:
            // unions reach teloxide types only via param_ty overrides.
            match items.first() {
                Some(first) => {
                    fallbacks.push(format!(
                        "{owner}: or type lowered to first alternative (teloxide dom_base fallback)"
                    ));
                    dom_base(first, owner, fallbacks)
                }
                None => {
                    fallbacks.push(format!("{owner}: empty or type lowered to String"));
                    Type::String
                }
            }
        }
        Ty::Unsupported(kind) => {
            fallbacks.push(format!(
                "{owner}: unsupported type {kind:?} lowered to String (teloxide dom_base fallback)"
            ));
            Type::String
        }
    }
}

/// Typed contract pins shared by object backends: each entry is
/// (field name, kind code, required). Kind codes: `int`, `string`,
/// `bool`, `bool:true`/`bool:false` (const value), `float`,
/// `ref:Name`, `array`, `array:int|string|bool|float|ref:Name`,
/// `or`, `any`. Exact-set: every field in `fields` must appear in
/// `spec` and vice versa. This is the semantic check that a frozen
/// byte-parity profile cannot provide: an IR kind/requiredness/
/// ref-target mutation fails here even if profile text is unchanged.
pub(crate) fn pin_field_kinds(
    owner: &str,
    fields: &[Field],
    spec: &[(&str, &str, bool)],
) -> Result<(), String> {
    fn kind_ok(ty: &Ty, kind: &str) -> bool {
        match kind {
            "any" => true,
            "int" => matches!(ty, Ty::Int { .. }),
            "string" => matches!(ty, Ty::Str { .. }),
            "float" => matches!(ty, Ty::Float),
            "bool" => matches!(ty, Ty::Bool { .. }),
            "bool:plain" => matches!(
                ty,
                Ty::Bool {
                    const_value: None,
                    ..
                }
            ),
            "bool:true" => matches!(
                ty,
                Ty::Bool {
                    const_value: Some(true),
                    ..
                }
            ),
            "bool:false" => matches!(
                ty,
                Ty::Bool {
                    const_value: Some(false),
                    ..
                }
            ),
            "or" => matches!(ty, Ty::Or(_)),
            "array" => matches!(ty, Ty::Array(_)),
            _ => {
                if let Some(name) = kind.strip_prefix("ref:") {
                    return matches!(ty, Ty::Ref(n) if n == name);
                }
                if let Some(inner) = kind.strip_prefix("array:") {
                    return match ty {
                        Ty::Array(box_ty) => kind_ok(box_ty, inner),
                        _ => false,
                    };
                }
                false
            }
        }
    }
    let spec_names: BTreeSet<&str> = spec.iter().map(|(n, _, _)| *n).collect();
    if spec_names.len() != spec.len() {
        return Err(format!("{owner}: duplicate names in field pin spec"));
    }
    let field_names: BTreeSet<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    if spec_names != field_names {
        return Err(format!(
            "{owner}: contract fields {field_names:?} != pin spec {spec_names:?}"
        ));
    }
    for (name, kind, required) in spec {
        let f = fields
            .iter()
            .find(|f| &f.name == name)
            .expect("exact-set checked above");
        if f.required != *required || !kind_ok(&f.ty, kind) {
            return Err(format!(
                "{owner}.{name}: contract drift (required={}, ty={:?}) != pin (required={required}, kind={kind})",
                f.required, f.ty
            ));
        }
    }
    check_object_facets(owner, fields)?;
    Ok(())
}

/// Pin a string field's `one_of` literal set exactly (order-free).
pub(crate) fn pin_string_one_of(
    owner: &str,
    fields: &[Field],
    name: &str,
    literals: &[&str],
) -> Result<(), String> {
    let f = fields
        .iter()
        .find(|f| f.name == name)
        .ok_or_else(|| format!("{owner}.{name}: missing in contract"))?;
    match &f.ty {
        Ty::Str { one_of, .. } => {
            let got: BTreeSet<&str> = one_of.iter().map(|s| s.as_str()).collect();
            let want: BTreeSet<&str> = literals.iter().copied().collect();
            if got == want && got.len() == one_of.len() {
                Ok(())
            } else {
                Err(format!(
                    "{owner}.{name}: one_of {one_of:?} != pinned {want:?}"
                ))
            }
        }
        other => Err(format!("{owner}.{name}: expected string, got {other:?}")),
    }
}

/// Reject bounds/literals/defaults on named fields: used where a
/// profile pins a narrow Rust integer width, so a future IR bound
/// cannot silently desync generated types (it must be reviewed).
pub(crate) fn pin_unbounded(owner: &str, fields: &[Field], names: &[&str]) -> Result<(), String> {
    for name in names {
        let f = fields
            .iter()
            .find(|f| &f.name == name)
            .ok_or_else(|| format!("{owner}.{name}: missing in contract"))?;
        let bounded = match &f.ty {
            Ty::Int {
                default,
                literals,
                min,
                max,
            } => default.is_some() || !literals.is_empty() || min.is_some() || max.is_some(),
            Ty::Str {
                default,
                min_len,
                max_len,
                ..
            } => default.is_some() || min_len.is_some() || max_len.is_some(),
            Ty::Array(inner) => match &**inner {
                Ty::Int {
                    default,
                    literals,
                    min,
                    max,
                } => default.is_some() || !literals.is_empty() || min.is_some() || max.is_some(),
                Ty::Str {
                    default,
                    min_len,
                    max_len,
                    ..
                } => default.is_some() || min_len.is_some() || max_len.is_some(),
                _ => false,
            },
            _ => false,
        };
        if bounded && !matches_documented_object_range(owner, f) {
            return Err(format!(
                "{owner}.{name}: contract gained bounds/literals/default {:?} but profile pins an unbounded Rust type; needs review",
                f.ty
            ));
        }
    }
    Ok(())
}

/// Expected discriminator literals per member object, pinned
/// from the teloxide IR at `be8d14bd` (string `default` promoted
/// to const by the teloxide adapter). This table is the
/// non-circular anchor for `pin_discriminator_literal`: contract
/// tagged-union literals are *derived from* the member consts
/// during resolution, so comparing member-vs-union alone is a
/// tautology (a literal mutation moves both sides). A new
/// discriminator member in IR must be added here deliberately.
pub const EXPECTED_DISCRIMINATOR_LITERALS: &[(&str, &str, &str)] = &[
    (
        "BackgroundFillFreeformGradient",
        "type",
        "freeform_gradient",
    ),
    ("BackgroundFillGradient", "type", "gradient"),
    ("BackgroundFillSolid", "type", "solid"),
    ("BackgroundTypeChatTheme", "type", "chat_theme"),
    ("BackgroundTypeFill", "type", "fill"),
    ("BackgroundTypePattern", "type", "pattern"),
    ("BackgroundTypeWallpaper", "type", "wallpaper"),
    (
        "BotCommandScopeAllChatAdministrators",
        "type",
        "all_chat_administrators",
    ),
    ("BotCommandScopeAllGroupChats", "type", "all_group_chats"),
    (
        "BotCommandScopeAllPrivateChats",
        "type",
        "all_private_chats",
    ),
    ("BotCommandScopeChat", "type", "chat"),
    (
        "BotCommandScopeChatAdministrators",
        "type",
        "chat_administrators",
    ),
    ("BotCommandScopeChatMember", "type", "chat_member"),
    ("BotCommandScopeDefault", "type", "default"),
    ("ChatBoostSourceGiftCode", "source", "gift_code"),
    ("ChatBoostSourceGiveaway", "source", "giveaway"),
    ("ChatBoostSourcePremium", "source", "premium"),
    ("ChatMemberAdministrator", "status", "administrator"),
    ("ChatMemberBanned", "status", "kicked"),
    ("ChatMemberLeft", "status", "left"),
    ("ChatMemberMember", "status", "member"),
    ("ChatMemberOwner", "status", "creator"),
    ("ChatMemberRestricted", "status", "restricted"),
    ("ChatShareThemeEmoji", "type", "emoji"),
    ("ChatShareThemeUniqueGift", "type", "unique_gift"),
    ("EmojiTypeCustomEmoji", "type", "custom_emoji"),
    ("EmojiTypeEmoji", "type", "emoji"),
    ("InlineQueryResultArticle", "type", "article"),
    ("InlineQueryResultAudio", "type", "audio"),
    ("InlineQueryResultCachedAudio", "type", "audio"),
    ("InlineQueryResultCachedDocument", "type", "document"),
    ("InlineQueryResultCachedGif", "type", "gif"),
    ("InlineQueryResultCachedMpeg4Gif", "type", "mpeg4_gif"),
    ("InlineQueryResultCachedPhoto", "type", "photo"),
    ("InlineQueryResultCachedSticker", "type", "sticker"),
    ("InlineQueryResultCachedVideo", "type", "video"),
    ("InlineQueryResultCachedVoice", "type", "voice"),
    ("InlineQueryResultContact", "type", "contact"),
    ("InlineQueryResultDocument", "type", "document"),
    ("InlineQueryResultGame", "type", "game"),
    ("InlineQueryResultGif", "type", "gif"),
    ("InlineQueryResultLocation", "type", "location"),
    ("InlineQueryResultMpeg4Gif", "type", "mpeg4_gif"),
    ("InlineQueryResultPhoto", "type", "photo"),
    ("InlineQueryResultVenue", "type", "venue"),
    ("InlineQueryResultVideo", "type", "video"),
    ("InlineQueryResultVoice", "type", "voice"),
    ("InputMediaAnimation", "type", "animation"),
    ("InputMediaAudio", "type", "audio"),
    ("InputMediaDocument", "type", "document"),
    ("InputMediaLink", "type", "link"),
    ("InputMediaLivePhoto", "type", "live_photo"),
    ("InputMediaLocation", "type", "location"),
    ("InputMediaPhoto", "type", "photo"),
    ("InputMediaSticker", "type", "sticker"),
    ("InputMediaVenue", "type", "venue"),
    ("InputMediaVideo", "type", "video"),
    ("InputMediaVoiceNote", "type", "voice_note"),
    ("InputPaidMediaLivePhoto", "type", "live_photo"),
    ("InputPaidMediaPhoto", "type", "photo"),
    ("InputPaidMediaVideo", "type", "video"),
    ("InputProfilePhotoAnimated", "type", "animated"),
    ("InputProfilePhotoStatic", "type", "static"),
    ("InputRichBlockAnchor", "type", "anchor"),
    ("InputRichBlockAnimation", "type", "animation"),
    ("InputRichBlockAudio", "type", "audio"),
    ("InputRichBlockBlockQuotation", "type", "blockquote"),
    ("InputRichBlockButtons", "type", "buttons"),
    ("InputRichBlockCollage", "type", "collage"),
    ("InputRichBlockDetails", "type", "details"),
    ("InputRichBlockDivider", "type", "divider"),
    ("InputRichBlockDocument", "type", "document"),
    (
        "InputRichBlockExpandableBlockQuotation",
        "type",
        "expandable_blockquote",
    ),
    ("InputRichBlockFooter", "type", "footer"),
    ("InputRichBlockList", "type", "list"),
    ("InputRichBlockMap", "type", "map"),
    (
        "InputRichBlockMathematicalExpression",
        "type",
        "mathematical_expression",
    ),
    ("InputRichBlockParagraph", "type", "paragraph"),
    ("InputRichBlockPhoto", "type", "photo"),
    ("InputRichBlockPreformatted", "type", "pre"),
    ("InputRichBlockPullQuotation", "type", "pullquote"),
    ("InputRichBlockSectionHeading", "type", "heading"),
    ("InputRichBlockSlideshow", "type", "slideshow"),
    ("InputRichBlockTable", "type", "table"),
    ("InputRichBlockThinking", "type", "thinking"),
    ("InputRichBlockVideo", "type", "video"),
    ("InputRichBlockVoiceNote", "type", "voice_note"),
    ("InputStoryContentPhoto", "type", "photo"),
    ("InputStoryContentVideo", "type", "video"),
    ("MenuButtonCommands", "type", "commands"),
    ("MenuButtonDefault", "type", "default"),
    ("MenuButtonWebApp", "type", "web_app"),
    ("MessageOriginChannel", "type", "channel"),
    ("MessageOriginChat", "type", "chat"),
    ("MessageOriginHiddenUser", "type", "hidden_user"),
    ("MessageOriginUser", "type", "user"),
    ("OwnedGiftRegular", "type", "regular"),
    ("OwnedGiftUnique", "type", "unique"),
    ("PaidMediaLivePhoto", "type", "live_photo"),
    ("PaidMediaPhoto", "type", "photo"),
    ("PaidMediaPreview", "type", "preview"),
    ("PaidMediaVideo", "type", "video"),
    ("PassportElementErrorDataField", "source", "data"),
    ("PassportElementErrorFile", "source", "file"),
    ("PassportElementErrorFiles", "source", "files"),
    ("PassportElementErrorFrontSide", "source", "front_side"),
    ("PassportElementErrorReverseSide", "source", "reverse_side"),
    ("PassportElementErrorSelfie", "source", "selfie"),
    (
        "PassportElementErrorTranslationFile",
        "source",
        "translation_file",
    ),
    (
        "PassportElementErrorTranslationFiles",
        "source",
        "translation_files",
    ),
    ("PassportElementErrorUnspecified", "source", "unspecified"),
    ("ReactionTypeCustomEmoji", "type", "custom_emoji"),
    ("ReactionTypeEmoji", "type", "emoji"),
    ("ReactionTypePaid", "type", "paid"),
    ("RevenueWithdrawalStateFailed", "type", "failed"),
    ("RevenueWithdrawalStatePending", "type", "pending"),
    ("RevenueWithdrawalStateSucceeded", "type", "succeeded"),
    ("RichBlockAnchor", "type", "anchor"),
    ("RichBlockAnimation", "type", "animation"),
    ("RichBlockAudio", "type", "audio"),
    ("RichBlockBlockQuotation", "type", "blockquote"),
    ("RichBlockButtons", "type", "buttons"),
    ("RichBlockCollage", "type", "collage"),
    ("RichBlockDetails", "type", "details"),
    ("RichBlockDivider", "type", "divider"),
    ("RichBlockDocument", "type", "document"),
    (
        "RichBlockExpandableBlockQuotation",
        "type",
        "expandable_blockquote",
    ),
    ("RichBlockFooter", "type", "footer"),
    ("RichBlockList", "type", "list"),
    ("RichBlockMap", "type", "map"),
    (
        "RichBlockMathematicalExpression",
        "type",
        "mathematical_expression",
    ),
    ("RichBlockParagraph", "type", "paragraph"),
    ("RichBlockPhoto", "type", "photo"),
    ("RichBlockPreformatted", "type", "pre"),
    ("RichBlockPullQuotation", "type", "pullquote"),
    ("RichBlockSectionHeading", "type", "heading"),
    ("RichBlockSlideshow", "type", "slideshow"),
    ("RichBlockTable", "type", "table"),
    ("RichBlockThinking", "type", "thinking"),
    ("RichBlockVideo", "type", "video"),
    ("RichBlockVoiceNote", "type", "voice_note"),
    ("RichTextAnchor", "type", "anchor"),
    ("RichTextAnchorLink", "type", "anchor_link"),
    ("RichTextBankCardNumber", "type", "bank_card_number"),
    ("RichTextBold", "type", "bold"),
    ("RichTextBotCommand", "type", "bot_command"),
    ("RichTextButton", "type", "button"),
    ("RichTextCashtag", "type", "cashtag"),
    ("RichTextCode", "type", "code"),
    ("RichTextCustomEmoji", "type", "custom_emoji"),
    ("RichTextDateTime", "type", "date_time"),
    ("RichTextEmailAddress", "type", "email_address"),
    ("RichTextHashtag", "type", "hashtag"),
    ("RichTextItalic", "type", "italic"),
    ("RichTextMarked", "type", "marked"),
    (
        "RichTextMathematicalExpression",
        "type",
        "mathematical_expression",
    ),
    ("RichTextMention", "type", "mention"),
    ("RichTextPhoneNumber", "type", "phone_number"),
    ("RichTextReference", "type", "reference"),
    ("RichTextReferenceLink", "type", "reference_link"),
    ("RichTextSpoiler", "type", "spoiler"),
    ("RichTextStrikethrough", "type", "strikethrough"),
    ("RichTextSubscript", "type", "subscript"),
    ("RichTextSuperscript", "type", "superscript"),
    ("RichTextTextMention", "type", "text_mention"),
    ("RichTextTonAddress", "type", "ton_address"),
    ("RichTextUnderline", "type", "underline"),
    ("RichTextUrl", "type", "url"),
    ("StoryAreaTypeLink", "type", "link"),
    ("StoryAreaTypeLocation", "type", "location"),
    (
        "StoryAreaTypeSuggestedReaction",
        "type",
        "suggested_reaction",
    ),
    ("StoryAreaTypeUniqueGift", "type", "unique_gift"),
    ("StoryAreaTypeWeather", "type", "weather"),
    (
        "TransactionPartnerAffiliateProgram",
        "type",
        "affiliate_program",
    ),
    ("TransactionPartnerChat", "type", "chat"),
    ("TransactionPartnerFragment", "type", "fragment"),
    ("TransactionPartnerOther", "type", "other"),
    ("TransactionPartnerTelegramAds", "type", "telegram_ads"),
    ("TransactionPartnerTelegramApi", "type", "telegram_api"),
    ("TransactionPartnerUser", "type", "user"),
    ("WidgetQueryTypeData", "type", "data"),
    ("WidgetQueryTypeSentTransaction", "type", "sent_transaction"),
    ("WidgetQueryTypeSignData", "type", "sign_data"),
];

pub fn expected_discriminator_literal(member: &str, field: &str) -> Option<&'static str> {
    EXPECTED_DISCRIMINATOR_LITERALS
        .iter()
        .find(|(m, f, _)| *m == member && *f == field)
        .map(|(_, _, lit)| *lit)
}

/// Pin a discriminator-omitted member's tag literal value: the
/// member struct's const field must equal the literal under which
/// a contract tagged union references this member. Checking only
/// `const_value.is_some()` (the previous pattern) let a literal
/// mutation (`"photo"` -> `"video"`) pass silently.
pub(crate) fn pin_discriminator_literal(
    contract: &Contract,
    member: &str,
    disc_field: &str,
) -> Result<String, String> {
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == member)
        .ok_or_else(|| format!("{member}: not in contract"))?;
    let ObjectKind::Struct(fields) = &obj.kind else {
        return Err(format!("{member}: not a struct object"));
    };
    let f = fields
        .iter()
        .find(|f| f.name == disc_field)
        .ok_or_else(|| format!("{member}.{disc_field}: missing"))?;
    let literal = match &f.ty {
        Ty::Str {
            const_value: Some(v),
            ..
        } => v.clone(),
        other => {
            return Err(format!(
                "{member}.{disc_field}: expected const string, got {other:?}"
            ));
        }
    };
    // Non-circular anchor: the pinned expected literal table.
    // (Tagged-union literals in the contract are derived from
    // these same member consts during resolution, so the parent
    // comparison below alone would be a tautology.)
    // Members of the pinned IR must be in the table (asserted by
    // the always-on harness completeness test); synthetic/unit
    // contracts fall back to the tagged-parent comparison below.
    let table_hit = match expected_discriminator_literal(member, disc_field) {
        Some(exp) if exp == literal => true,
        Some(exp) => {
            return Err(format!(
                "{member}.{disc_field}: const {literal:?} != pinned expected {exp:?} (discriminator literal mutation)"
            ));
        }
        None => false,
    };
    let mut parents: Vec<(String, String)> = Vec::new();
    for o in &contract.objects {
        if let ObjectKind::TaggedUnion { variants, .. } = &o.kind {
            for (lit, ty) in variants {
                if ty == member {
                    parents.push((o.name.clone(), lit.clone()));
                }
            }
        }
    }
    if parents.is_empty() {
        // No tagged parent: the pinned expected-literal table
        // above is authoritative (untagged-union members such as
        // InlineQueryResult* carry no literals in the contract).
        // Without a table entry either, fail closed.
        if table_hit {
            return Ok(literal);
        }
        return Err(format!(
            "{member}: no pinned expected discriminator literal and no tagged-union parent"
        ));
    }
    for (parent, lit) in &parents {
        if *lit != literal {
            return Err(format!(
                "{member}.{disc_field}: const {literal:?} != tagged union {parent} literal {lit:?}"
            ));
        }
    }
    Ok(literal)
}

/// Pin a const string field to an explicit expected literal (for
/// members with no union parent in the contract, e.g.
/// InputMediaVoiceNote, whose teloxide enum home is outside the
/// pinned IR union elements).
pub(crate) fn pin_const_literal(
    contract: &Contract,
    member: &str,
    disc_field: &str,
    expected: &str,
) -> Result<(), String> {
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == member)
        .ok_or_else(|| format!("{member}: not in contract"))?;
    let ObjectKind::Struct(fields) = &obj.kind else {
        return Err(format!("{member}: not a struct object"));
    };
    let f = fields
        .iter()
        .find(|f| f.name == disc_field)
        .ok_or_else(|| format!("{member}.{disc_field}: missing"))?;
    match &f.ty {
        Ty::Str {
            const_value: Some(v),
            ..
        } if v == expected => Ok(()),
        other => Err(format!(
            "{member}.{disc_field}: expected const {expected:?}, got {other:?}"
        )),
    }
}

/// Pin a string field's exact length bounds (from the pinned IR).
/// Bounded strings in teloxide render as plain `String` (bounds
/// are documentation), so a bound mutation in IR is otherwise
/// invisible to generated output — pinning occurrences makes the
/// drift a deliberate, reviewed change.
pub(crate) fn pin_string_len(
    owner: &str,
    fields: &[Field],
    name: &str,
    min_len: Option<i64>,
    max_len: Option<i64>,
) -> Result<(), String> {
    let f = fields
        .iter()
        .find(|f| f.name == name)
        .ok_or_else(|| format!("{owner}.{name}: missing in contract"))?;
    match &f.ty {
        Ty::Str {
            min_len: mn,
            max_len: mx,
            ..
        } if *mn == min_len && *mx == max_len => Ok(()),
        other => Err(format!(
            "{owner}.{name}: expected string len bounds ({min_len:?}..={max_len:?}), got {other:?}"
        )),
    }
}

/// Newly documented numeric bounds. Historical profiles still exercise
/// the original signatures; the current profile requires the exact bounds.
type ObjectRangePin = (&'static str, &'static str, i64, i64, Option<i64>);
const DOCUMENTED_OBJECT_RANGE_PINS: &[ObjectRangePin] = &[
    ("BackgroundFillGradient", "rotation_angle", 0, 359, None),
    ("BackgroundTypeFill", "dark_theme_dimming", 0, 100, None),
    ("BackgroundTypePattern", "intensity", 0, 100, None),
    (
        "BackgroundTypeWallpaper",
        "dark_theme_dimming",
        0,
        100,
        None,
    ),
    ("Birthdate", "day", 1, 31, None),
    ("Birthdate", "month", 1, 12, None),
    (
        "BusinessOpeningHoursInterval",
        "closing_minute",
        0,
        11520,
        None,
    ),
    (
        "BusinessOpeningHoursInterval",
        "opening_minute",
        0,
        10080,
        None,
    ),
    ("ChatInviteLink", "member_limit", 1, 99999, None),
    ("InlineQueryResultLocation", "heading", 1, 360, None),
    (
        "InlineQueryResultLocation",
        "proximity_alert_radius",
        1,
        100000,
        None,
    ),
    ("InputLocationMessageContent", "heading", 1, 360, None),
    (
        "InputLocationMessageContent",
        "proximity_alert_radius",
        1,
        100000,
        None,
    ),
    ("InputRichBlockMap", "height", 0, 10000, None),
    ("InputRichBlockMap", "width", 0, 10000, None),
    ("InputRichBlockMap", "zoom", 0, 24, None),
    ("InputRichBlockSectionHeading", "size", 1, 6, None),
    ("KeyboardButtonRequestUsers", "max_quantity", 1, 10, Some(1)),
    ("Location", "heading", 1, 360, None),
    ("RichBlockSectionHeading", "size", 1, 6, None),
    ("StarTransaction", "nanostar_amount", 0, 999999999, None),
];

fn matches_documented_object_range(owner: &str, field: &Field) -> bool {
    DOCUMENTED_OBJECT_RANGE_PINS
        .iter()
        .any(|&(object, name, lo, hi, value)| {
            object == owner
                && name == field.name
                && matches!(
                    &field.ty,
                    Ty::Int { min: Some(min), max: Some(max), default, literals }
                        if *min == lo && *max == hi && *default == value && literals.is_empty()
                )
        })
}

/// Facet precondition for object fields: every field's facet
/// signature must equal its pinned signature (additions,
/// deletions, and changes all fail). Used by `pin_field_kinds`
/// and by modules with manual field loops.
pub(crate) fn check_object_facets(owner: &str, fields: &[Field]) -> Result<(), String> {
    for f in fields {
        if matches_documented_object_range(owner, f) {
            continue;
        }
        let sig = facet_signature(&f.ty);
        let pinned = OBJECT_FACET_PINS
            .iter()
            .find(|(o, field, _)| *o == owner && *field == f.name)
            .map(|(_, _, s)| *s);
        match (pinned, sig.is_empty()) {
            (Some(pin), false) if pin == sig => {}
            (Some(pin), true) => {
                return Err(format!(
                    "{owner}.{}: facet {pin} deleted (semantic precondition)",
                    f.name
                ));
            }
            (Some(pin), false) => {
                return Err(format!(
                    "{owner}.{}: facet {sig} != pinned {pin} (semantic precondition)",
                    f.name
                ));
            }
            (None, false) => {
                return Err(format!(
                    "{owner}.{}: unpinned facet {sig} (semantic precondition)",
                    f.name
                ));
            }
            (None, true) => {}
        }
    }
    Ok(())
}

/// Profile-side type pin: when a pin exists for (owner, field),
/// the profile's type string must equal it exactly. Completeness
/// (every profile field pinned) is harness-asserted per module.
pub(crate) fn check_profile_ty(
    owner: &str,
    field: &str,
    actual: &str,
    pins: &[(&str, &str, &str)],
) -> Result<(), String> {
    if let Some((_, _, pin)) = pins.iter().find(|(o, f, _)| *o == owner && *f == field) {
        if pin != &actual {
            return Err(format!(
                "{owner}.{field}: profile type {actual} != pinned {pin} (semantic precondition)"
            ));
        }
    }
    Ok(())
}

/// One canonical docs-fingerprint part: `key\0doc\0attrs`.
pub(crate) fn doc_part(parts: &mut Vec<String>, key: &str, doc: Option<&str>, attrs: &[String]) {
    parts.push(format!(
        "{key}\0{}\0{}",
        doc.unwrap_or(""),
        attrs.join("\n")
    ));
}

/// sha256 over canonical parts (each part + '\n'), hex-encoded.
pub(crate) fn docs_fingerprint(parts: &[String]) -> String {
    use sha2::Digest;
    use std::fmt::Write as _;
    let mut h = sha2::Sha256::new();
    for part in parts {
        h.update(part.as_bytes());
        h.update(b"\n");
    }
    let mut hex = String::with_capacity(64);
    for b in h.finalize() {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

/// Compare a module's docs fingerprint against its pinned hash.
pub(crate) fn check_docs_fingerprint(
    owner: &str,
    parts: &[String],
    expected: &str,
) -> Result<(), String> {
    let got = docs_fingerprint(parts);
    if got != expected {
        return Err(format!(
            "{owner}: docs fingerprint {got} != pinned {expected} (doc/attrs mutation)"
        ));
    }
    Ok(())
}

/// Three-valued cfg evaluation: Pos = expression implies `test`
/// when true, Neg = implies `not(test)`, Unknown = neither.
/// `not(not(test))` is Pos; `all` is Pos if any arg is Pos, Neg
/// if any arg is Neg; `any` is Pos only if every arg is Pos
/// (vacuously Pos when empty), Neg only if every arg is Neg.
/// Whole-ident matching (`testament` != `test`).
pub(crate) fn cfg_implies_test(tokens: proc_macro2::TokenStream) -> bool {
    use proc_macro2::{Delimiter, TokenTree};
    #[derive(Clone, Copy, PartialEq)]
    enum CfgVal {
        Pos,
        Neg,
        Unknown,
    }
    fn parse_expr(toks: &[TokenTree], pos: &mut usize) -> CfgVal {
        match toks.get(*pos) {
            Some(TokenTree::Ident(id)) => {
                let name = id.to_string();
                *pos += 1;
                if matches!(toks.get(*pos), Some(TokenTree::Punct(p)) if p.as_char() == '=') {
                    *pos += 1;
                    if *pos < toks.len() {
                        *pos += 1;
                    }
                    return CfgVal::Unknown;
                }
                match name.as_str() {
                    "test" => CfgVal::Pos,
                    "all" | "any" | "not" => {
                        let inner: Vec<TokenTree> = match toks.get(*pos) {
                            Some(TokenTree::Group(g))
                                if g.delimiter() == Delimiter::Parenthesis =>
                            {
                                *pos += 1;
                                g.stream().into_iter().collect()
                            }
                            _ => return CfgVal::Unknown,
                        };
                        let mut args: Vec<CfgVal> = Vec::new();
                        let mut pp = 0usize;
                        while pp < inner.len() {
                            if matches!(&inner[pp], TokenTree::Punct(c) if c.as_char() == ',') {
                                pp += 1;
                                continue;
                            }
                            args.push(parse_expr(&inner, &mut pp));
                        }
                        match name.as_str() {
                            "all" => {
                                if args.iter().any(|b| *b == CfgVal::Pos) {
                                    CfgVal::Pos
                                } else if args.iter().any(|b| *b == CfgVal::Neg) {
                                    CfgVal::Neg
                                } else {
                                    CfgVal::Unknown
                                }
                            }
                            "any" => {
                                if args.is_empty() || args.iter().all(|b| *b == CfgVal::Pos) {
                                    CfgVal::Pos
                                } else if args.iter().all(|b| *b == CfgVal::Neg) {
                                    CfgVal::Neg
                                } else {
                                    CfgVal::Unknown
                                }
                            }
                            _ => match args.first() {
                                Some(CfgVal::Pos) => CfgVal::Neg,
                                Some(CfgVal::Neg) => CfgVal::Pos,
                                _ => CfgVal::Unknown,
                            },
                        }
                    }
                    _ => {
                        if matches!(toks.get(*pos), Some(TokenTree::Group(_))) {
                            *pos += 1;
                        }
                        CfgVal::Unknown
                    }
                }
            }
            Some(_) => {
                *pos += 1;
                CfgVal::Unknown
            }
            None => CfgVal::Unknown,
        }
    }
    let toks: Vec<TokenTree> = tokens.into_iter().collect();
    let mut pos = 0usize;
    parse_expr(&toks, &mut pos) == CfgVal::Pos
}

pub(crate) fn attrs_imply_cfg_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("cfg")
            && match &a.meta {
                syn::Meta::List(list) => cfg_implies_test(list.tokens.clone()),
                _ => false,
            }
    })
}

fn field_doc(f: &Field, ctx: &DocLinkContext) -> Doc {
    doc_from(&f.description, &f.links, ctx)
}

/// Lower the shared Contract plus compatibility profile into
/// teloxide's `Schema` (pre-patch, mirroring `schema_from_ir::generate`).
/// Returns the schema and fallback diagnostics for every place
/// teloxide's historical silent fallbacks fired.
/// Contract-multipart methods whose payload type is NOT detected
/// as multipart by leaf autodetection (`InputFile|InputSticker|
/// InputProfilePhoto` only; no `Vec` recursion) — composite
/// carriers. Verified against teloxide at `be8d14bd`
/// (`requests/multipart_payload.rs`, `bot/api.rs`):
/// - handwritten `MultipartPayload` impls exist for the payload
///   types of: sendPaidMedia, sendMediaGroup, sendPoll, postStory,
///   editStory, editMessageMedia, createNewStickerSet (plus the
///   synthetic `editMessageMediaInline`, which has no contract
///   method and is therefore not in this IR-scoped list);
/// - the remaining four (sendChecklist, editMessageChecklist,
///   editEphemeralMessageText, sendRichMessageDraft) are
///   `JsonRequest` in teloxide despite the IR multipart flag:
///   autodetect-empty correctly reproduces that.
///
/// In both subgroups the profile multipart list must stay empty
/// (enforced in `build_schema`): adding entries would silently
/// flip the wire format away from teloxide. The other 20 pinned
/// multipart methods have an explicit profile list (3) or a shallow
/// leaf-autodetect carrier (17).
pub const MULTIPART_NON_AUTODETECT_METHODS: &[&str] = &[
    // handwritten MultipartPayload impl in teloxide target
    "sendPaidMedia",
    "sendMediaGroup",
    "sendPoll",
    "postStory",
    "editStory",
    "editMessageMedia",
    "createNewStickerSet",
    // JsonRequest in teloxide despite IR multipart flag
    "sendChecklist",
    "editMessageChecklist",
    "editEphemeralMessageText",
    "sendRichMessageDraft",
];

/// Teloxide newtype/enum names whose wire representation is an
/// integer (for `Ty::Int` params). Derived from the pinned
/// profile inventory; a name here asserts "this Rust type stands
/// for an integer on the wire" — adding a name is a reviewed
/// semantic decision, like the discriminator table.
const INT_NEWTYPES: &[&str] = &[
    "ChatId",
    "LivePeriod",
    "MessageId",
    "Rgb",
    "Seconds",
    "StoryId",
    "ThreadId",
    "TopicId",
    "UserId",
];

/// Teloxide newtype/enum names whose wire representation is a
/// string (for `Ty::Str` params).
const STR_NEWTYPES: &[&str] = &[
    "AllowedUpdate",
    "BusinessConnectionId",
    "CallbackQueryId",
    "CallbackQueryMode",
    "ChatAction",
    "ChatJoinRequestQueryResult",
    "CustomEmojiId",
    "DiceEmoji",
    "EffectId",
    "FileId",
    "GiftId",
    "InlineQueryId",
    "OwnedGiftId",
    "ParseMode",
    "PollType",
    "PreCheckoutQueryId",
    "ShippingQueryId",
    "StickerFormat",
    "StickerType",
    "TelegramTransactionId",
];

const ALBUM_MEDIA_TYPES: [&str; 5] = [
    "InputMediaAudio",
    "InputMediaDocument",
    "InputMediaLivePhoto",
    "InputMediaPhoto",
    "InputMediaVideo",
];

fn exact_album_members(items: &[Ty]) -> bool {
    items.len() == ALBUM_MEDIA_TYPES.len()
        && ALBUM_MEDIA_TYPES.iter().all(|member| {
            items
                .iter()
                .any(|item| matches!(item, Ty::Ref(name) if name == member))
        })
}

fn derive_album_parameter(ty: &Ty, required: bool) -> Result<Type, String> {
    if required
        && matches!(ty, Ty::Array(items) if matches!(items.as_ref(), Ty::Or(members) if exact_album_members(members)))
    {
        return Ok(Type::ArrayOf(Box::new(Type::RawTy(
            "InputMediaGroupItem".into(),
        ))));
    }
    Err(format!(
        "sendMediaGroup.media: cannot lower changed album contract {ty:?} (required={required}) to InputMediaGroupItem"
    ))
}

/// Rust naming/representation choices, not Bot API wire overrides.
/// These bindings only name an existing contract shape; explicit
/// method-specific exceptions and their stricter pins remain in force.
#[derive(Clone, Copy)]
enum RustArgumentRole {
    ChatRecipient,
    BusinessConnection,
    MessageEffect,
    ParseMode,
}

impl RustArgumentRole {
    fn for_parameter(name: &str) -> Option<Self> {
        match name {
            "chat_id" | "from_chat_id" => Some(Self::ChatRecipient),
            "business_connection_id" => Some(Self::BusinessConnection),
            "message_effect_id" => Some(Self::MessageEffect),
            "parse_mode"
            | "custom_description_parse_mode"
            | "description_parse_mode"
            | "explanation_parse_mode"
            | "question_parse_mode"
            | "text_parse_mode" => Some(Self::ParseMode),
            _ => None,
        }
    }

    fn bind(self, ty: &Ty, required: bool) -> Option<Type> {
        let rust_name = match (self, ty) {
            (Self::ChatRecipient, Ty::Or(alternatives))
                if alternatives.len() == 2
                    && alternatives.iter().any(|ty| matches!(ty, Ty::Int { .. }))
                    && alternatives.iter().any(|ty| matches!(ty, Ty::Str { .. })) =>
            {
                "Recipient"
            }
            (Self::BusinessConnection, Ty::Str { .. }) => "BusinessConnectionId",
            (Self::MessageEffect, Ty::Str { .. }) => "EffectId",
            (Self::ParseMode, Ty::Str { .. }) => "ParseMode",
            _ => return None,
        };
        let bound = Type::RawTy(rust_name.into());
        Some(if required {
            bound
        } else {
            Type::Option(Box::new(bound))
        })
    }
}

/// The historical fixture is deliberately kept intact for comparison.
/// The current profile must express these repeated names in the typed
/// layer rather than by reintroducing field-level overrides.
pub fn check_no_redundant_rust_argument_bindings(
    contract: &Contract,
    profile: &TeloxideProfile,
) -> Result<(), String> {
    for method in &contract.methods {
        let Some(overrides) = profile.methods.get(&method.name) else {
            continue;
        };
        for arg in &method.args {
            // The IR member is the lookup key. Never infer from an
            // override's desired type or from a method-name prefix.
            let Some(bound) = RustArgumentRole::for_parameter(&arg.name)
                .and_then(|role| role.bind(&arg.ty, arg.required))
            else {
                continue;
            };
            if overrides
                .param_ty
                .get(&arg.name)
                .is_some_and(|ty| ty.to_string() == bound.to_string())
            {
                return Err(format!(
                    "{}.{} repeats the typed Rust binding {bound}; remove its param_ty override",
                    method.name, arg.name
                ));
            }
        }
    }
    Ok(())
}

fn override_compatible(contract_ty: &Ty, ov: &Type) -> bool {
    fn raw_name(t: &Type) -> Option<&str> {
        match t {
            Type::RawTy(n) => Some(n.as_str()),
            _ => None,
        }
    }
    fn plain_int() -> Ty {
        Ty::Int {
            default: None,
            literals: vec![],
            min: None,
            max: None,
        }
    }
    match contract_ty {
        Ty::Int { .. } => {
            matches!(
                ov,
                Type::u8 | Type::u16 | Type::u32 | Type::i32 | Type::u64 | Type::i64
            ) || raw_name(ov).is_some_and(|n| INT_NEWTYPES.contains(&n))
        }
        Ty::Str { .. } => {
            matches!(ov, Type::String | Type::Url)
                || raw_name(ov).is_some_and(|n| STR_NEWTYPES.contains(&n))
        }
        Ty::Bool { const_value, .. } => {
            matches!(ov, Type::bool) || (*const_value == Some(true) && matches!(ov, Type::True))
        }
        Ty::Float => matches!(ov, Type::f64),
        Ty::Ref(name) => {
            raw_name(ov) == Some(name.as_str())
                || (name == "InlineKeyboardMarkup" && raw_name(ov) == Some("ReplyMarkup"))
        }
        Ty::Array(inner) => match ov {
            Type::ArrayOf(ov_inner) => override_compatible(inner, ov_inner),
            _ => false,
        },
        Ty::Or(items) => {
            // Exact-set semantics per override class: an `Or` is
            // compatible only with its classified teloxide lowering,
            // not with "any compatible member" (that let member
            // additions/deletions/retargets pass silently).
            let raw = raw_name(ov);
            let has_int = items.iter().any(|t| matches!(t, Ty::Int { .. }));
            let has_str = items.iter().any(|t| matches!(t, Ty::Str { .. }));
            let ref_set: std::collections::BTreeSet<&str> = items
                .iter()
                .filter_map(|t| match t {
                    Ty::Ref(n) => Some(n.as_str()),
                    _ => None,
                })
                .collect();
            let all_refs = ref_set.len() == items.len();
            if raw == Some("Recipient") {
                return items.len() == 2 && has_int && has_str;
            }
            if raw == Some("ReplyMarkup") {
                return items.len() == 4
                    && all_refs
                    && ref_set
                        == [
                            "InlineKeyboardMarkup",
                            "ReplyKeyboardMarkup",
                            "ReplyKeyboardRemove",
                            "ForceReply",
                        ]
                        .into_iter()
                        .collect::<std::collections::BTreeSet<_>>();
            }
            if raw == Some("InputFile") {
                return items.len() == 2
                    && has_str
                    && items
                        .iter()
                        .any(|t| matches!(t, Ty::Ref(n) if n == "InputFile"));
            }
            // Only historical override profiles use the broad Rust union.
            if raw == Some("InputMedia") {
                return exact_album_members(items);
            }
            if raw == Some("Message") {
                return items.len() == 2
                    && items
                        .iter()
                        .any(|t| matches!(t, Ty::Ref(n) if n == "Message"))
                    && items.iter().any(|t| {
                        matches!(
                            t,
                            Ty::Bool {
                                const_value: Some(true),
                                ..
                            }
                        )
                    });
            }
            // int|string pair lowered to the int side (ChatId cases):
            // exact pair, int-compatible override.
            if items.len() == 2 && has_int && has_str {
                return override_compatible(&plain_int(), ov);
            }
            // Single-alternative unions collapse to the alternative.
            items.len() == 1 && override_compatible(&items[0], ov)
        }
        // An override cannot legitimize a contract type the
        // resolver itself could not interpret.
        Ty::Unsupported(_) => false,
    }
}

/// Canonical facet signature of a contract type ("" when trivial:
/// no bounds/literals/defaults/one_of/const on the top node,
/// recursing into arrays). Compared against facet pins so a
/// bound/one_of mutation under a narrow override fails even
/// though the rendered Rust type text is unchanged.
pub fn facet_signature(ty: &Ty) -> String {
    fn opt_i(v: &Option<i64>) -> String {
        match v {
            Some(x) => x.to_string(),
            None => "-".to_string(),
        }
    }
    fn opt_b(v: &Option<bool>) -> String {
        match v {
            Some(true) => "true".to_string(),
            Some(false) => "false".to_string(),
            None => "-".to_string(),
        }
    }
    // Length-prefixed encoding: injective even for strings
    // containing separators or the "-" sentinel itself.
    fn enc(s: &str) -> String {
        format!("s{}:{s}", s.len())
    }
    fn opt_s(v: &Option<String>) -> String {
        match v {
            Some(x) => enc(x),
            None => "-".to_string(),
        }
    }
    match ty {
        Ty::Int {
            default,
            literals,
            min,
            max,
        } => {
            if default.is_none() && literals.is_empty() && min.is_none() && max.is_none() {
                String::new()
            } else {
                let lits = if literals.is_empty() {
                    "-".to_string()
                } else {
                    literals
                        .iter()
                        .map(|x| x.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                };
                format!(
                    "int[min={} max={} default={} literals={}]",
                    opt_i(min),
                    opt_i(max),
                    opt_i(default),
                    lits
                )
            }
        }
        Ty::Str {
            one_of,
            const_value,
            default,
            min_len,
            max_len,
        } => {
            if one_of.is_empty()
                && const_value.is_none()
                && default.is_none()
                && min_len.is_none()
                && max_len.is_none()
            {
                String::new()
            } else {
                let oo = if one_of.is_empty() {
                    "-".to_string()
                } else {
                    // Contract order preserved (resolve dedups);
                    // length-prefixing keeps the join injective.
                    one_of.iter().map(|x| enc(x)).collect::<Vec<_>>().join("|")
                };
                format!(
                    "str[min_len={} max_len={} default={} one_of={} const={}]",
                    opt_i(min_len),
                    opt_i(max_len),
                    opt_s(default),
                    oo,
                    opt_s(const_value)
                )
            }
        }
        Ty::Bool {
            const_value,
            default,
        } => {
            if const_value.is_none() && default.is_none() {
                String::new()
            } else {
                format!(
                    "bool[const={} default={}]",
                    opt_b(const_value),
                    opt_b(default)
                )
            }
        }
        Ty::Array(inner) => {
            let inner_sig = facet_signature(inner);
            if inner_sig.is_empty() {
                String::new()
            } else {
                format!("array<{inner_sig}>")
            }
        }
        Ty::Or(items) => {
            if items.iter().all(|t| facet_signature(t).is_empty()) {
                String::new()
            } else {
                let parts: Vec<String> = items
                    .iter()
                    .map(|t| {
                        let sig = facet_signature(t);
                        if sig.is_empty() { kind_marker(t) } else { sig }
                    })
                    .collect();
                format!("or[{}]", parts.join(","))
            }
        }
        _ => String::new(),
    }
}

/// Kind marker for a facet-free type (used inside `or[...]` facet
/// signatures and by `param_signature`).
fn kind_marker(ty: &Ty) -> String {
    match ty {
        Ty::Int { .. } => "int".to_string(),
        Ty::Str { .. } => "str".to_string(),
        Ty::Bool { .. } => "bool".to_string(),
        Ty::Float => "float".to_string(),
        Ty::Ref(n) => format!("ref:{n}"),
        Ty::Array(inner) => format!("array<{}>", param_signature(inner)),
        Ty::Or(items) => {
            let parts: Vec<String> = items.iter().map(param_signature).collect();
            format!("or[{}]", parts.join(","))
        }
        Ty::Unsupported(k) => format!("unsupported:{k}"),
    }
}

/// Full parameter signature: facet signature when nontrivial,
/// otherwise the bare kind marker. Pins for every pinned method
/// param/return use this, so kind mutations and facet
/// additions/deletions (including inside `Or`/`Array`) all change
/// the signature.
pub fn param_signature(ty: &Ty) -> String {
    let sig = facet_signature(ty);
    if sig.is_empty() { kind_marker(ty) } else { sig }
}

/// Semantic precondition for one `param_ty`/`return_ty` override:
/// Option-wrapping must match requiredness (except the classified
/// conditional-bare pairs, and only while still optional), the
/// base type must be relation-compatible with the contract `Ty`
/// it replaces (exact-set `Or` semantics), and any nontrivial
/// facet signature must equal its pinned signature. Returns Err
/// on violation — an IR mutation under an unchanged profile
/// override is caught here even though override text is unchanged.
fn method_parameter_pin(
    method: &str,
    param: &str,
    profile: &TeloxideProfile,
) -> Option<&'static str> {
    if profile.scoped_bool_defaults
        && matches!(
            (method, param),
            ("sendPoll", "allows_revoting") | ("promoteChatMember", "can_restrict_members")
        )
    {
        return Some("bool|opt");
    }
    if profile.documented_numeric_domains {
        match (method, param) {
            ("createChatInviteLink", "member_limit") => {
                return Some("int[min=1 max=99999 default=- literals=-]|opt");
            }
            ("createChatSubscriptionInviteLink", "subscription_period") => {
                return Some("int[min=- max=- default=- literals=2592000]|req");
            }
            ("createChatSubscriptionInviteLink", "subscription_price") => {
                return Some("int[min=1 max=10000 default=- literals=-]|req");
            }
            ("createInvoiceLink", "subscription_period") => {
                return Some("int[min=- max=- default=- literals=2592000]|opt");
            }
            ("editChatInviteLink", "member_limit") => {
                return Some("int[min=1 max=99999 default=- literals=-]|opt");
            }
            ("editMessageLiveLocation", "heading") => {
                return Some("int[min=1 max=360 default=- literals=-]|opt");
            }
            ("editMessageLiveLocation", "proximity_alert_radius") => {
                return Some("int[min=1 max=100000 default=- literals=-]|opt");
            }
            ("editSharedWidgetData", "cache_time") => {
                return Some("int[min=5 max=3600 default=- literals=-]|opt");
            }
            ("getBusinessAccountGifts", "limit") => {
                return Some("int[min=1 max=100 default=100 literals=-]|opt");
            }
            ("getChatGifts", "limit") => {
                return Some("int[min=1 max=100 default=100 literals=-]|opt");
            }
            ("getUserGifts", "limit") => {
                return Some("int[min=1 max=100 default=100 literals=-]|opt");
            }
            ("getUserPersonalChatMessages", "limit") => {
                return Some("int[min=1 max=20 default=- literals=-]|req");
            }
            ("sendLocation", "heading") => {
                return Some("int[min=1 max=360 default=- literals=-]|opt");
            }
            ("sendLocation", "proximity_alert_radius") => {
                return Some("int[min=1 max=100000 default=- literals=-]|opt");
            }
            ("sendPaidMedia", "star_count") => {
                return Some("int[min=1 max=25000 default=- literals=-]|req");
            }
            ("sendPoll", "open_period") => {
                return Some("int[min=5 max=2628000 default=- literals=-]|opt");
            }
            ("transferBusinessAccountStars", "star_count") => {
                return Some("int[min=1 max=10000 default=- literals=-]|req");
            }
            _ => {}
        }
    }
    if profile.complete_documented_literals {
        match (method, param) {
            ("setMySettings", "inline_feedback_share_denominator") => {
                return Some("int[min=- max=- default=- literals=0,1,10,100,1000]|opt");
            }
            ("postStory" | "repostStory", "active_period") => {
                return Some("int[min=- max=- default=- literals=21600,43200,86400,172800]|req");
            }
            _ => {}
        }
    }
    METHOD_PARAM_PINS
        .iter()
        .find(|(m, p, _)| *m == method && *p == param)
        .map(|(_, _, pin)| *pin)
}

fn check_override_precondition(
    owner: &str,
    method: &str,
    param: &str,
    contract_ty: &Ty,
    required: bool,
    ov: &Type,
    profile: &TeloxideProfile,
) -> Result<(), String> {
    let (wrapped, base) = match ov {
        Type::Option(inner) => (true, inner.as_ref()),
        other => (false, other),
    };
    let conditional_bare = CONDITIONAL_BARE_OVERRIDES.contains(&(method, param));
    if conditional_bare && required {
        return Err(format!(
            "build_schema: {owner}: conditional-bare override pair must stay optional (requiredness flip)"
        ));
    }
    let expect_wrapped = !required;
    let bad_wrap = wrapped != expect_wrapped && (!conditional_bare || required || wrapped);
    if bad_wrap {
        return Err(format!(
            "build_schema: {owner}: override {ov} Option-wrapping != requiredness (required={required}) (semantic precondition)"
        ));
    }
    if !override_compatible(contract_ty, base) {
        return Err(format!(
            "build_schema: {owner}: override {ov} is not compatible with contract type {contract_ty:?} (semantic precondition)"
        ));
    }
    // Kind+facet+requiredness signature compare (unconditional
    // when a pin exists): additions, deletions, requiredness
    // flips, and Or/Array-nested facet changes all alter it.
    let sig = if param == "<return>" {
        param_signature(contract_ty)
    } else {
        format!(
            "{}|{}",
            param_signature(contract_ty),
            if required { "req" } else { "opt" }
        )
    };
    let pinned: Option<&str> = if param == "<return>" {
        RETURN_PARAM_PINS
            .iter()
            .find(|(m, _)| *m == method)
            .map(|(_, s)| *s)
    } else {
        method_parameter_pin(method, param, profile)
    };
    if let Some(pin_sig) = pinned {
        if pin_sig != sig {
            return Err(format!(
                "build_schema: {owner}: contract param signature {sig} != pinned {pin_sig} (semantic precondition)"
            ));
        }
    }
    Ok(())
}

/// Pinned synthetic sibling pointers (`""` = none), generated
/// from the pinned profile `synthetic_methods`.
pub const SYNTHETIC_SIBLING_PINS: &[(&str, &str)] = &[
    ("editMessageCaptionInline", "editMessageCaption"),
    ("editMessageLiveLocationInline", "editMessageLiveLocation"),
    ("editMessageMediaInline", "editMessageMedia"),
    ("editMessageReplyMarkupInline", "editMessageReplyMarkup"),
    ("editMessageTextInline", "editMessageText"),
    ("editMessageWidgetDataInline", "editMessageWidgetData"),
    ("getChatMembersCount", ""),
    ("kickChatMember", ""),
    ("sendGiftChat", "sendGift"),
    ("setGameScoreInline", "setGameScore"),
    ("stopMessageLiveLocationInline", "stopMessageLiveLocation"),
];

/// Pinned synthetic-method param/return types (rendered `Type`),
/// generated from the pinned profile `synthetic_methods`.
pub const SYNTHETIC_TY_PINS: &[(&str, &str, &str)] = &[
    ("editMessageCaptionInline", "inline_message_id", "String"),
    (
        "editMessageCaptionInline",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("editMessageCaptionInline", "caption", "Option<String>"),
    (
        "editMessageCaptionInline",
        "parse_mode",
        "Option<ParseMode>",
    ),
    (
        "editMessageCaptionInline",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    (
        "editMessageCaptionInline",
        "show_caption_above_media",
        "Option<bool>",
    ),
    (
        "editMessageCaptionInline",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("editMessageCaptionInline", "<return>", "True"),
    (
        "editMessageLiveLocationInline",
        "inline_message_id",
        "String",
    ),
    ("editMessageLiveLocationInline", "latitude", "f64"),
    ("editMessageLiveLocationInline", "longitude", "f64"),
    (
        "editMessageLiveLocationInline",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    (
        "editMessageLiveLocationInline",
        "live_period",
        "Option<LivePeriod>",
    ),
    (
        "editMessageLiveLocationInline",
        "horizontal_accuracy",
        "Option<f64>",
    ),
    ("editMessageLiveLocationInline", "heading", "Option<u16>"),
    (
        "editMessageLiveLocationInline",
        "proximity_alert_radius",
        "Option<u32>",
    ),
    (
        "editMessageLiveLocationInline",
        "reply_markup",
        "Option<ReplyMarkup>",
    ),
    ("editMessageLiveLocationInline", "<return>", "True"),
    ("editMessageMediaInline", "inline_message_id", "String"),
    ("editMessageMediaInline", "media", "InputMedia"),
    (
        "editMessageMediaInline",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    (
        "editMessageMediaInline",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("editMessageMediaInline", "<return>", "True"),
    (
        "editMessageReplyMarkupInline",
        "inline_message_id",
        "String",
    ),
    (
        "editMessageReplyMarkupInline",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    (
        "editMessageReplyMarkupInline",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("editMessageReplyMarkupInline", "<return>", "True"),
    ("editMessageTextInline", "inline_message_id", "String"),
    ("editMessageTextInline", "text", "String"),
    (
        "editMessageTextInline",
        "rich_message",
        "Option<InputRichMessage>",
    ),
    (
        "editMessageTextInline",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("editMessageTextInline", "parse_mode", "Option<ParseMode>"),
    (
        "editMessageTextInline",
        "entities",
        "Option<Vec<MessageEntity>>",
    ),
    (
        "editMessageTextInline",
        "link_preview_options",
        "Option<LinkPreviewOptions>",
    ),
    (
        "editMessageTextInline",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("editMessageTextInline", "<return>", "True"),
    ("editMessageWidgetDataInline", "inline_message_id", "String"),
    (
        "editMessageWidgetDataInline",
        "public_data",
        "Option<String>",
    ),
    ("editMessageWidgetDataInline", "chat_data", "Option<String>"),
    ("editMessageWidgetDataInline", "<return>", "True"),
    ("getChatMembersCount", "chat_id", "Recipient"),
    ("getChatMembersCount", "<return>", "u32"),
    ("kickChatMember", "chat_id", "Recipient"),
    ("kickChatMember", "user_id", "UserId"),
    ("kickChatMember", "until_date", "Option<u64>"),
    ("kickChatMember", "revoke_messages", "Option<bool>"),
    ("kickChatMember", "<return>", "True"),
    ("sendGiftChat", "chat_id", "Recipient"),
    ("sendGiftChat", "gift_id", "GiftId"),
    ("sendGiftChat", "pay_for_upgrade", "Option<bool>"),
    ("sendGiftChat", "text", "Option<String>"),
    ("sendGiftChat", "text_parse_mode", "Option<ParseMode>"),
    (
        "sendGiftChat",
        "text_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("sendGiftChat", "<return>", "True"),
    ("setGameScoreInline", "user_id", "UserId"),
    ("setGameScoreInline", "score", "u64"),
    ("setGameScoreInline", "force", "Option<bool>"),
    ("setGameScoreInline", "disable_edit_message", "Option<bool>"),
    ("setGameScoreInline", "inline_message_id", "String"),
    ("setGameScoreInline", "<return>", "True"),
    (
        "stopMessageLiveLocationInline",
        "inline_message_id",
        "String",
    ),
    (
        "stopMessageLiveLocationInline",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    (
        "stopMessageLiveLocationInline",
        "reply_markup",
        "Option<ReplyMarkup>",
    ),
    ("stopMessageLiveLocationInline", "<return>", "True"),
];

/// Pinned destination-add param types (rendered `Type`).
pub const DEST_ADD_TY_PINS: &[(&str, &str, &str)] =
    &[("getGameHighScores", "target", "TargetMessage")];

/// Pinned param signatures (kind+facet+requiredness) for every
/// method param in the pinned IR, generated from the resolved
/// contract. Bidirectional harness check vs the same computation.
pub const METHOD_PARAM_PINS: &[(&str, &str, &str)] = &[
    ("getUpdates", "offset", "int|opt"),
    (
        "getUpdates",
        "limit",
        "int[min=1 max=100 default=100 literals=-]|opt",
    ),
    (
        "getUpdates",
        "timeout",
        "int[min=- max=- default=0 literals=-]|opt",
    ),
    ("getUpdates", "allowed_updates", "array<str>|opt"),
    ("setWebhook", "url", "str|req"),
    ("setWebhook", "certificate", "ref:InputFile|opt"),
    ("setWebhook", "ip_address", "str|opt"),
    (
        "setWebhook",
        "max_connections",
        "int[min=- max=- default=40 literals=-]|opt",
    ),
    ("setWebhook", "allowed_updates", "array<str>|opt"),
    ("setWebhook", "drop_pending_updates", "bool|opt"),
    (
        "setWebhook",
        "secret_token",
        "str[min_len=1 max_len=256 default=- one_of=- const=-]|opt",
    ),
    ("deleteWebhook", "drop_pending_updates", "bool|opt"),
    ("sendMessage", "business_connection_id", "str|opt"),
    ("sendMessage", "chat_id", "or[int,str]|opt"),
    ("sendMessage", "message_thread_id", "int|opt"),
    ("sendMessage", "direct_messages_topic_id", "int|opt"),
    (
        "sendMessage",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    (
        "sendMessage",
        "text",
        "str[min_len=1 max_len=4096 default=- one_of=- const=-]|req",
    ),
    ("sendMessage", "parse_mode", "str|opt"),
    ("sendMessage", "entities", "array<ref:MessageEntity>|opt"),
    (
        "sendMessage",
        "link_preview_options",
        "ref:LinkPreviewOptions|opt",
    ),
    ("sendMessage", "disable_notification", "bool|opt"),
    ("sendMessage", "protect_content", "bool|opt"),
    ("sendMessage", "allow_paid_broadcast", "bool|opt"),
    ("sendMessage", "message_effect_id", "str|opt"),
    (
        "sendMessage",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("sendMessage", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendMessage",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("forwardMessage", "chat_id", "or[int,str]|req"),
    ("forwardMessage", "message_thread_id", "int|opt"),
    ("forwardMessage", "direct_messages_topic_id", "int|opt"),
    ("forwardMessage", "from_chat_id", "or[int,str]|req"),
    ("forwardMessage", "video_start_timestamp", "int|opt"),
    ("forwardMessage", "disable_notification", "bool|opt"),
    ("forwardMessage", "protect_content", "bool|opt"),
    ("forwardMessage", "message_effect_id", "str|opt"),
    (
        "forwardMessage",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("forwardMessage", "message_id", "int|req"),
    ("forwardMessages", "chat_id", "or[int,str]|req"),
    ("forwardMessages", "message_thread_id", "int|opt"),
    ("forwardMessages", "direct_messages_topic_id", "int|opt"),
    ("forwardMessages", "from_chat_id", "or[int,str]|req"),
    ("forwardMessages", "message_ids", "array<int>|req"),
    ("forwardMessages", "disable_notification", "bool|opt"),
    ("forwardMessages", "protect_content", "bool|opt"),
    ("copyMessage", "chat_id", "or[int,str]|req"),
    ("copyMessage", "message_thread_id", "int|opt"),
    ("copyMessage", "direct_messages_topic_id", "int|opt"),
    ("copyMessage", "from_chat_id", "or[int,str]|req"),
    ("copyMessage", "message_id", "int|req"),
    ("copyMessage", "video_start_timestamp", "int|opt"),
    (
        "copyMessage",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("copyMessage", "parse_mode", "str|opt"),
    (
        "copyMessage",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("copyMessage", "show_caption_above_media", "bool|opt"),
    ("copyMessage", "disable_notification", "bool|opt"),
    ("copyMessage", "protect_content", "bool|opt"),
    ("copyMessage", "allow_paid_broadcast", "bool|opt"),
    ("copyMessage", "message_effect_id", "str|opt"),
    (
        "copyMessage",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("copyMessage", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "copyMessage",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("copyMessages", "chat_id", "or[int,str]|req"),
    ("copyMessages", "message_thread_id", "int|opt"),
    ("copyMessages", "direct_messages_topic_id", "int|opt"),
    ("copyMessages", "from_chat_id", "or[int,str]|req"),
    ("copyMessages", "message_ids", "array<int>|req"),
    ("copyMessages", "disable_notification", "bool|opt"),
    ("copyMessages", "protect_content", "bool|opt"),
    ("copyMessages", "remove_caption", "bool|opt"),
    ("sendPhoto", "business_connection_id", "str|opt"),
    ("sendPhoto", "chat_id", "or[int,str]|opt"),
    ("sendPhoto", "message_thread_id", "int|opt"),
    ("sendPhoto", "direct_messages_topic_id", "int|opt"),
    (
        "sendPhoto",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendPhoto", "photo", "or[ref:InputFile,str]|req"),
    (
        "sendPhoto",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendPhoto", "parse_mode", "str|opt"),
    (
        "sendPhoto",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendPhoto", "show_caption_above_media", "bool|opt"),
    ("sendPhoto", "has_spoiler", "bool|opt"),
    ("sendPhoto", "disable_notification", "bool|opt"),
    ("sendPhoto", "protect_content", "bool|opt"),
    ("sendPhoto", "allow_paid_broadcast", "bool|opt"),
    ("sendPhoto", "message_effect_id", "str|opt"),
    (
        "sendPhoto",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("sendPhoto", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendPhoto",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendLivePhoto", "business_connection_id", "str|opt"),
    ("sendLivePhoto", "chat_id", "or[int,str]|opt"),
    ("sendLivePhoto", "message_thread_id", "int|opt"),
    ("sendLivePhoto", "direct_messages_topic_id", "int|opt"),
    (
        "sendLivePhoto",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendLivePhoto", "live_photo", "or[ref:InputFile,str]|req"),
    ("sendLivePhoto", "photo", "or[ref:InputFile,str]|req"),
    (
        "sendLivePhoto",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendLivePhoto", "parse_mode", "str|opt"),
    (
        "sendLivePhoto",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendLivePhoto", "show_caption_above_media", "bool|opt"),
    ("sendLivePhoto", "has_spoiler", "bool|opt"),
    ("sendLivePhoto", "disable_notification", "bool|opt"),
    ("sendLivePhoto", "protect_content", "bool|opt"),
    ("sendLivePhoto", "allow_paid_broadcast", "bool|opt"),
    ("sendLivePhoto", "message_effect_id", "str|opt"),
    (
        "sendLivePhoto",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    (
        "sendLivePhoto",
        "reply_parameters",
        "ref:ReplyParameters|opt",
    ),
    (
        "sendLivePhoto",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendAudio", "business_connection_id", "str|opt"),
    ("sendAudio", "chat_id", "or[int,str]|opt"),
    ("sendAudio", "message_thread_id", "int|opt"),
    ("sendAudio", "direct_messages_topic_id", "int|opt"),
    (
        "sendAudio",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendAudio", "audio", "or[ref:InputFile,str]|req"),
    (
        "sendAudio",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendAudio", "parse_mode", "str|opt"),
    (
        "sendAudio",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendAudio", "duration", "int|opt"),
    ("sendAudio", "performer", "str|opt"),
    ("sendAudio", "title", "str|opt"),
    ("sendAudio", "thumbnail", "or[ref:InputFile,str]|opt"),
    ("sendAudio", "disable_notification", "bool|opt"),
    ("sendAudio", "protect_content", "bool|opt"),
    ("sendAudio", "allow_paid_broadcast", "bool|opt"),
    ("sendAudio", "message_effect_id", "str|opt"),
    (
        "sendAudio",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("sendAudio", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendAudio",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendDocument", "business_connection_id", "str|opt"),
    ("sendDocument", "chat_id", "or[int,str]|opt"),
    ("sendDocument", "message_thread_id", "int|opt"),
    ("sendDocument", "direct_messages_topic_id", "int|opt"),
    (
        "sendDocument",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendDocument", "document", "or[ref:InputFile,str]|req"),
    ("sendDocument", "thumbnail", "or[ref:InputFile,str]|opt"),
    (
        "sendDocument",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendDocument", "parse_mode", "str|opt"),
    (
        "sendDocument",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendDocument", "disable_content_type_detection", "bool|opt"),
    ("sendDocument", "disable_notification", "bool|opt"),
    ("sendDocument", "protect_content", "bool|opt"),
    ("sendDocument", "allow_paid_broadcast", "bool|opt"),
    ("sendDocument", "message_effect_id", "str|opt"),
    (
        "sendDocument",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    (
        "sendDocument",
        "reply_parameters",
        "ref:ReplyParameters|opt",
    ),
    (
        "sendDocument",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendVideo", "business_connection_id", "str|opt"),
    ("sendVideo", "chat_id", "or[int,str]|opt"),
    ("sendVideo", "message_thread_id", "int|opt"),
    ("sendVideo", "direct_messages_topic_id", "int|opt"),
    (
        "sendVideo",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendVideo", "video", "or[ref:InputFile,str]|req"),
    ("sendVideo", "duration", "int|opt"),
    ("sendVideo", "width", "int|opt"),
    ("sendVideo", "height", "int|opt"),
    ("sendVideo", "thumbnail", "or[ref:InputFile,str]|opt"),
    ("sendVideo", "cover", "or[ref:InputFile,str]|opt"),
    ("sendVideo", "start_timestamp", "int|opt"),
    (
        "sendVideo",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendVideo", "parse_mode", "str|opt"),
    (
        "sendVideo",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendVideo", "show_caption_above_media", "bool|opt"),
    ("sendVideo", "has_spoiler", "bool|opt"),
    ("sendVideo", "supports_streaming", "bool|opt"),
    ("sendVideo", "disable_notification", "bool|opt"),
    ("sendVideo", "protect_content", "bool|opt"),
    ("sendVideo", "allow_paid_broadcast", "bool|opt"),
    ("sendVideo", "message_effect_id", "str|opt"),
    (
        "sendVideo",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("sendVideo", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendVideo",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendAnimation", "business_connection_id", "str|opt"),
    ("sendAnimation", "chat_id", "or[int,str]|opt"),
    ("sendAnimation", "message_thread_id", "int|opt"),
    ("sendAnimation", "direct_messages_topic_id", "int|opt"),
    (
        "sendAnimation",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendAnimation", "animation", "or[ref:InputFile,str]|req"),
    ("sendAnimation", "duration", "int|opt"),
    ("sendAnimation", "width", "int|opt"),
    ("sendAnimation", "height", "int|opt"),
    ("sendAnimation", "thumbnail", "or[ref:InputFile,str]|opt"),
    (
        "sendAnimation",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendAnimation", "parse_mode", "str|opt"),
    (
        "sendAnimation",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendAnimation", "show_caption_above_media", "bool|opt"),
    ("sendAnimation", "has_spoiler", "bool|opt"),
    ("sendAnimation", "disable_notification", "bool|opt"),
    ("sendAnimation", "protect_content", "bool|opt"),
    ("sendAnimation", "allow_paid_broadcast", "bool|opt"),
    ("sendAnimation", "message_effect_id", "str|opt"),
    (
        "sendAnimation",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    (
        "sendAnimation",
        "reply_parameters",
        "ref:ReplyParameters|opt",
    ),
    (
        "sendAnimation",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendVoice", "business_connection_id", "str|opt"),
    ("sendVoice", "chat_id", "or[int,str]|opt"),
    ("sendVoice", "message_thread_id", "int|opt"),
    ("sendVoice", "direct_messages_topic_id", "int|opt"),
    (
        "sendVoice",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendVoice", "voice", "or[ref:InputFile,str]|req"),
    (
        "sendVoice",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendVoice", "parse_mode", "str|opt"),
    (
        "sendVoice",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendVoice", "duration", "int|opt"),
    ("sendVoice", "disable_notification", "bool|opt"),
    ("sendVoice", "protect_content", "bool|opt"),
    ("sendVoice", "allow_paid_broadcast", "bool|opt"),
    ("sendVoice", "message_effect_id", "str|opt"),
    (
        "sendVoice",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("sendVoice", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendVoice",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendVideoNote", "business_connection_id", "str|opt"),
    ("sendVideoNote", "chat_id", "or[int,str]|opt"),
    ("sendVideoNote", "message_thread_id", "int|opt"),
    ("sendVideoNote", "direct_messages_topic_id", "int|opt"),
    (
        "sendVideoNote",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendVideoNote", "video_note", "or[ref:InputFile,str]|req"),
    ("sendVideoNote", "duration", "int|opt"),
    ("sendVideoNote", "length", "int|opt"),
    ("sendVideoNote", "thumbnail", "or[ref:InputFile,str]|opt"),
    ("sendVideoNote", "disable_notification", "bool|opt"),
    ("sendVideoNote", "protect_content", "bool|opt"),
    ("sendVideoNote", "allow_paid_broadcast", "bool|opt"),
    ("sendVideoNote", "message_effect_id", "str|opt"),
    (
        "sendVideoNote",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    (
        "sendVideoNote",
        "reply_parameters",
        "ref:ReplyParameters|opt",
    ),
    (
        "sendVideoNote",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendWidget", "chat_id", "or[int,str]|req"),
    ("sendWidget", "message_thread_id", "int|opt"),
    ("sendWidget", "html", "str|req"),
    ("sendWidget", "width", "int|opt"),
    ("sendWidget", "height", "int|opt"),
    ("sendWidget", "public_data", "str|opt"),
    ("sendWidget", "chat_data", "str|opt"),
    (
        "sendWidget",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendWidget", "parse_mode", "str|opt"),
    (
        "sendWidget",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendWidget", "show_caption_above_media", "bool|opt"),
    ("sendWidget", "allow_queries", "bool|opt"),
    ("sendWidget", "is_shared", "bool|opt"),
    ("sendWidget", "disable_notification", "bool|opt"),
    ("sendWidget", "protect_content", "bool|opt"),
    ("sendWidget", "allow_paid_broadcast", "bool|opt"),
    ("sendWidget", "message_effect_id", "str|opt"),
    ("sendWidget", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendWidget",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendSharedWidget", "chat_id", "or[int,str]|req"),
    ("sendSharedWidget", "message_thread_id", "int|opt"),
    ("sendSharedWidget", "widget_id", "str|req"),
    ("sendSharedWidget", "chat_data", "str|opt"),
    (
        "sendSharedWidget",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendSharedWidget", "parse_mode", "str|opt"),
    (
        "sendSharedWidget",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendSharedWidget", "show_caption_above_media", "bool|opt"),
    ("sendSharedWidget", "disable_notification", "bool|opt"),
    ("sendSharedWidget", "protect_content", "bool|opt"),
    ("sendSharedWidget", "allow_paid_broadcast", "bool|opt"),
    ("sendSharedWidget", "message_effect_id", "str|opt"),
    (
        "sendSharedWidget",
        "reply_parameters",
        "ref:ReplyParameters|opt",
    ),
    (
        "sendSharedWidget",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendPaidMedia", "business_connection_id", "str|opt"),
    ("sendPaidMedia", "chat_id", "or[int,str]|req"),
    ("sendPaidMedia", "message_thread_id", "int|opt"),
    ("sendPaidMedia", "direct_messages_topic_id", "int|opt"),
    ("sendPaidMedia", "star_count", "int|req"),
    ("sendPaidMedia", "media", "array<ref:InputPaidMedia>|req"),
    ("sendPaidMedia", "payload", "str|opt"),
    (
        "sendPaidMedia",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendPaidMedia", "parse_mode", "str|opt"),
    (
        "sendPaidMedia",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendPaidMedia", "show_caption_above_media", "bool|opt"),
    ("sendPaidMedia", "disable_notification", "bool|opt"),
    ("sendPaidMedia", "protect_content", "bool|opt"),
    ("sendPaidMedia", "allow_paid_broadcast", "bool|opt"),
    (
        "sendPaidMedia",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    (
        "sendPaidMedia",
        "reply_parameters",
        "ref:ReplyParameters|opt",
    ),
    (
        "sendPaidMedia",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendMediaGroup", "business_connection_id", "str|opt"),
    ("sendMediaGroup", "chat_id", "or[int,str]|req"),
    ("sendMediaGroup", "message_thread_id", "int|opt"),
    ("sendMediaGroup", "direct_messages_topic_id", "int|opt"),
    (
        "sendMediaGroup",
        "media",
        "array<or[ref:InputMediaAudio,ref:InputMediaDocument,ref:InputMediaLivePhoto,ref:InputMediaPhoto,ref:InputMediaVideo]>|req",
    ),
    ("sendMediaGroup", "disable_notification", "bool|opt"),
    ("sendMediaGroup", "protect_content", "bool|opt"),
    ("sendMediaGroup", "allow_paid_broadcast", "bool|opt"),
    ("sendMediaGroup", "message_effect_id", "str|opt"),
    (
        "sendMediaGroup",
        "reply_parameters",
        "ref:ReplyParameters|opt",
    ),
    ("sendLocation", "business_connection_id", "str|opt"),
    ("sendLocation", "chat_id", "or[int,str]|opt"),
    ("sendLocation", "message_thread_id", "int|opt"),
    ("sendLocation", "direct_messages_topic_id", "int|opt"),
    (
        "sendLocation",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendLocation", "latitude", "float|req"),
    ("sendLocation", "longitude", "float|req"),
    ("sendLocation", "horizontal_accuracy", "float|opt"),
    ("sendLocation", "live_period", "int|opt"),
    ("sendLocation", "heading", "int|opt"),
    ("sendLocation", "proximity_alert_radius", "int|opt"),
    ("sendLocation", "disable_notification", "bool|opt"),
    ("sendLocation", "protect_content", "bool|opt"),
    ("sendLocation", "allow_paid_broadcast", "bool|opt"),
    ("sendLocation", "message_effect_id", "str|opt"),
    (
        "sendLocation",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    (
        "sendLocation",
        "reply_parameters",
        "ref:ReplyParameters|opt",
    ),
    (
        "sendLocation",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendVenue", "business_connection_id", "str|opt"),
    ("sendVenue", "chat_id", "or[int,str]|opt"),
    ("sendVenue", "message_thread_id", "int|opt"),
    ("sendVenue", "direct_messages_topic_id", "int|opt"),
    (
        "sendVenue",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendVenue", "latitude", "float|req"),
    ("sendVenue", "longitude", "float|req"),
    ("sendVenue", "title", "str|req"),
    ("sendVenue", "address", "str|req"),
    ("sendVenue", "foursquare_id", "str|opt"),
    ("sendVenue", "foursquare_type", "str|opt"),
    ("sendVenue", "google_place_id", "str|opt"),
    ("sendVenue", "google_place_type", "str|opt"),
    ("sendVenue", "disable_notification", "bool|opt"),
    ("sendVenue", "protect_content", "bool|opt"),
    ("sendVenue", "allow_paid_broadcast", "bool|opt"),
    ("sendVenue", "message_effect_id", "str|opt"),
    (
        "sendVenue",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("sendVenue", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendVenue",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendContact", "business_connection_id", "str|opt"),
    ("sendContact", "chat_id", "or[int,str]|opt"),
    ("sendContact", "message_thread_id", "int|opt"),
    ("sendContact", "direct_messages_topic_id", "int|opt"),
    (
        "sendContact",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendContact", "phone_number", "str|req"),
    ("sendContact", "first_name", "str|req"),
    ("sendContact", "last_name", "str|opt"),
    ("sendContact", "vcard", "str|opt"),
    ("sendContact", "disable_notification", "bool|opt"),
    ("sendContact", "protect_content", "bool|opt"),
    ("sendContact", "allow_paid_broadcast", "bool|opt"),
    ("sendContact", "message_effect_id", "str|opt"),
    (
        "sendContact",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("sendContact", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendContact",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendPoll", "business_connection_id", "str|opt"),
    ("sendPoll", "chat_id", "or[int,str]|req"),
    ("sendPoll", "message_thread_id", "int|opt"),
    (
        "sendPoll",
        "question",
        "str[min_len=1 max_len=300 default=- one_of=- const=-]|req",
    ),
    ("sendPoll", "question_parse_mode", "str|opt"),
    (
        "sendPoll",
        "question_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendPoll", "options", "array<ref:InputPollOption>|req"),
    ("sendPoll", "is_anonymous", "bool[const=- default=true]|opt"),
    (
        "sendPoll",
        "type",
        "str[min_len=- max_len=- default=s7:regular one_of=s4:quiz|s7:regular const=-]|opt",
    ),
    (
        "sendPoll",
        "allows_multiple_answers",
        "bool[const=- default=false]|opt",
    ),
    (
        "sendPoll",
        "allows_revoting",
        "bool[const=- default=false]|opt",
    ),
    ("sendPoll", "shuffle_options", "bool|opt"),
    ("sendPoll", "allow_adding_options", "bool|opt"),
    ("sendPoll", "hide_results_until_closes", "bool|opt"),
    ("sendPoll", "members_only", "bool|opt"),
    ("sendPoll", "country_codes", "array<str>|opt"),
    ("sendPoll", "correct_option_ids", "array<int>|opt"),
    (
        "sendPoll",
        "explanation",
        "str[min_len=0 max_len=200 default=- one_of=- const=-]|opt",
    ),
    ("sendPoll", "explanation_parse_mode", "str|opt"),
    (
        "sendPoll",
        "explanation_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendPoll", "explanation_media", "ref:InputPollMedia|opt"),
    ("sendPoll", "open_period", "int|opt"),
    ("sendPoll", "close_date", "int|opt"),
    ("sendPoll", "is_closed", "bool|opt"),
    (
        "sendPoll",
        "description",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("sendPoll", "description_parse_mode", "str|opt"),
    (
        "sendPoll",
        "description_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendPoll", "media", "ref:InputPollMedia|opt"),
    ("sendPoll", "disable_notification", "bool|opt"),
    ("sendPoll", "protect_content", "bool|opt"),
    ("sendPoll", "allow_paid_broadcast", "bool|opt"),
    ("sendPoll", "message_effect_id", "str|opt"),
    ("sendPoll", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendPoll",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendChecklist", "business_connection_id", "str|req"),
    ("sendChecklist", "chat_id", "or[int,str]|req"),
    ("sendChecklist", "checklist", "ref:InputChecklist|req"),
    ("sendChecklist", "disable_notification", "bool|opt"),
    ("sendChecklist", "protect_content", "bool|opt"),
    ("sendChecklist", "message_effect_id", "str|opt"),
    (
        "sendChecklist",
        "reply_parameters",
        "ref:ReplyParameters|opt",
    ),
    (
        "sendChecklist",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    ("sendDice", "business_connection_id", "str|opt"),
    ("sendDice", "chat_id", "or[int,str]|req"),
    ("sendDice", "message_thread_id", "int|opt"),
    ("sendDice", "direct_messages_topic_id", "int|opt"),
    (
        "sendDice",
        "emoji",
        "str[min_len=- max_len=- default=s4:🎲 one_of=s4:🎲|s4:🎯|s4:🏀|s3:⚽|s4:🎳|s4:🎰 const=-]|opt",
    ),
    ("sendDice", "disable_notification", "bool|opt"),
    ("sendDice", "protect_content", "bool|opt"),
    ("sendDice", "allow_paid_broadcast", "bool|opt"),
    ("sendDice", "message_effect_id", "str|opt"),
    (
        "sendDice",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("sendDice", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendDice",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendMessageDraft", "chat_id", "int|req"),
    ("sendMessageDraft", "message_thread_id", "int|opt"),
    ("sendMessageDraft", "draft_id", "int|req"),
    (
        "sendMessageDraft",
        "text",
        "str[min_len=0 max_len=4096 default=- one_of=- const=-]|opt",
    ),
    ("sendMessageDraft", "parse_mode", "str|opt"),
    (
        "sendMessageDraft",
        "entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("sendMessageDraft", "can_stop", "bool|opt"),
    ("sendMessageDraft", "keep_on_stop", "bool|opt"),
    ("sendChatAction", "business_connection_id", "str|opt"),
    ("sendChatAction", "chat_id", "or[int,str]|req"),
    ("sendChatAction", "message_thread_id", "int|opt"),
    (
        "sendChatAction",
        "action",
        "str[min_len=- max_len=- default=- one_of=s6:typing|s12:upload_photo|s12:record_video|s12:upload_video|s12:record_voice|s12:upload_voice|s15:upload_document|s14:choose_sticker|s13:find_location|s17:record_video_note|s17:upload_video_note const=-]|req",
    ),
    ("setMessageReaction", "chat_id", "or[int,str]|req"),
    ("setMessageReaction", "message_id", "int|req"),
    (
        "setMessageReaction",
        "reaction",
        "array<ref:ReactionType>|opt",
    ),
    ("setMessageReaction", "is_big", "bool|opt"),
    ("getUserProfilePhotos", "user_id", "int|req"),
    ("getUserProfilePhotos", "offset", "int|opt"),
    (
        "getUserProfilePhotos",
        "limit",
        "int[min=1 max=100 default=100 literals=-]|opt",
    ),
    ("getUserProfileAudios", "user_id", "int|req"),
    ("getUserProfileAudios", "offset", "int|opt"),
    (
        "getUserProfileAudios",
        "limit",
        "int[min=1 max=100 default=100 literals=-]|opt",
    ),
    ("setUserEmojiStatus", "user_id", "int|req"),
    (
        "setUserEmojiStatus",
        "emoji_status_custom_emoji_id",
        "str|opt",
    ),
    (
        "setUserEmojiStatus",
        "emoji_status_expiration_date",
        "int|opt",
    ),
    ("getFile", "file_id", "str|req"),
    ("banChatMember", "chat_id", "or[int,str]|req"),
    ("banChatMember", "user_id", "int|req"),
    ("banChatMember", "until_date", "int|opt"),
    ("banChatMember", "revoke_messages", "bool|opt"),
    ("unbanChatMember", "chat_id", "or[int,str]|req"),
    ("unbanChatMember", "user_id", "int|req"),
    ("unbanChatMember", "only_if_banned", "bool|opt"),
    ("restrictChatMember", "chat_id", "or[int,str]|req"),
    ("restrictChatMember", "user_id", "int|req"),
    (
        "restrictChatMember",
        "permissions",
        "ref:ChatPermissions|req",
    ),
    (
        "restrictChatMember",
        "use_independent_chat_permissions",
        "bool|opt",
    ),
    ("restrictChatMember", "until_date", "int|opt"),
    ("promoteChatMember", "chat_id", "or[int,str]|req"),
    ("promoteChatMember", "user_id", "int|req"),
    ("promoteChatMember", "is_anonymous", "bool|opt"),
    ("promoteChatMember", "can_manage_chat", "bool|opt"),
    ("promoteChatMember", "can_delete_messages", "bool|opt"),
    ("promoteChatMember", "can_manage_video_chats", "bool|opt"),
    (
        "promoteChatMember",
        "can_restrict_members",
        "bool[const=- default=true]|opt",
    ),
    ("promoteChatMember", "can_promote_members", "bool|opt"),
    ("promoteChatMember", "can_change_info", "bool|opt"),
    ("promoteChatMember", "can_invite_users", "bool|opt"),
    ("promoteChatMember", "can_post_stories", "bool|opt"),
    ("promoteChatMember", "can_edit_stories", "bool|opt"),
    ("promoteChatMember", "can_delete_stories", "bool|opt"),
    ("promoteChatMember", "can_post_messages", "bool|opt"),
    ("promoteChatMember", "can_edit_messages", "bool|opt"),
    ("promoteChatMember", "can_pin_messages", "bool|opt"),
    ("promoteChatMember", "can_manage_topics", "bool|opt"),
    (
        "promoteChatMember",
        "can_manage_direct_messages",
        "bool|opt",
    ),
    ("promoteChatMember", "can_manage_tags", "bool|opt"),
    ("promoteChatMember", "can_send_welcome_messages", "bool|opt"),
    (
        "setChatAdministratorCustomTitle",
        "chat_id",
        "or[int,str]|req",
    ),
    ("setChatAdministratorCustomTitle", "user_id", "int|req"),
    (
        "setChatAdministratorCustomTitle",
        "custom_title",
        "str[min_len=0 max_len=16 default=- one_of=- const=-]|req",
    ),
    ("setChatMemberTag", "chat_id", "or[int,str]|req"),
    ("setChatMemberTag", "user_id", "int|req"),
    (
        "setChatMemberTag",
        "tag",
        "str[min_len=0 max_len=16 default=- one_of=- const=-]|opt",
    ),
    ("banChatSenderChat", "chat_id", "or[int,str]|req"),
    ("banChatSenderChat", "sender_chat_id", "int|req"),
    ("unbanChatSenderChat", "chat_id", "or[int,str]|req"),
    ("unbanChatSenderChat", "sender_chat_id", "int|req"),
    ("setChatPermissions", "chat_id", "or[int,str]|req"),
    (
        "setChatPermissions",
        "permissions",
        "ref:ChatPermissions|req",
    ),
    (
        "setChatPermissions",
        "use_independent_chat_permissions",
        "bool|opt",
    ),
    ("exportChatInviteLink", "chat_id", "or[int,str]|req"),
    ("createChatInviteLink", "chat_id", "or[int,str]|req"),
    (
        "createChatInviteLink",
        "name",
        "str[min_len=0 max_len=32 default=- one_of=- const=-]|opt",
    ),
    ("createChatInviteLink", "expire_date", "int|opt"),
    ("createChatInviteLink", "member_limit", "int|opt"),
    ("createChatInviteLink", "creates_join_request", "bool|opt"),
    ("editChatInviteLink", "chat_id", "or[int,str]|req"),
    ("editChatInviteLink", "invite_link", "str|req"),
    (
        "editChatInviteLink",
        "name",
        "str[min_len=0 max_len=32 default=- one_of=- const=-]|opt",
    ),
    ("editChatInviteLink", "expire_date", "int|opt"),
    ("editChatInviteLink", "member_limit", "int|opt"),
    ("editChatInviteLink", "creates_join_request", "bool|opt"),
    (
        "createChatSubscriptionInviteLink",
        "chat_id",
        "or[int,str]|req",
    ),
    (
        "createChatSubscriptionInviteLink",
        "name",
        "str[min_len=0 max_len=32 default=- one_of=- const=-]|opt",
    ),
    (
        "createChatSubscriptionInviteLink",
        "subscription_period",
        "int|req",
    ),
    (
        "createChatSubscriptionInviteLink",
        "subscription_price",
        "int|req",
    ),
    (
        "editChatSubscriptionInviteLink",
        "chat_id",
        "or[int,str]|req",
    ),
    ("editChatSubscriptionInviteLink", "invite_link", "str|req"),
    (
        "editChatSubscriptionInviteLink",
        "name",
        "str[min_len=0 max_len=32 default=- one_of=- const=-]|opt",
    ),
    ("revokeChatInviteLink", "chat_id", "or[int,str]|req"),
    ("revokeChatInviteLink", "invite_link", "str|req"),
    ("approveChatJoinRequest", "chat_id", "or[int,str]|req"),
    ("approveChatJoinRequest", "user_id", "int|req"),
    ("declineChatJoinRequest", "chat_id", "or[int,str]|req"),
    ("declineChatJoinRequest", "user_id", "int|req"),
    (
        "answerChatJoinRequestQuery",
        "chat_join_request_query_id",
        "str|req",
    ),
    (
        "answerChatJoinRequestQuery",
        "result",
        "str[min_len=- max_len=- default=- one_of=s7:approve|s7:decline|s5:queue const=-]|req",
    ),
    (
        "sendChatJoinRequestWebApp",
        "chat_join_request_query_id",
        "str|req",
    ),
    ("sendChatJoinRequestWebApp", "web_app_url", "str|req"),
    ("setChatPhoto", "chat_id", "or[int,str]|req"),
    ("setChatPhoto", "photo", "ref:InputFile|req"),
    ("deleteChatPhoto", "chat_id", "or[int,str]|req"),
    ("setChatTitle", "chat_id", "or[int,str]|req"),
    (
        "setChatTitle",
        "title",
        "str[min_len=1 max_len=128 default=- one_of=- const=-]|req",
    ),
    ("setChatDescription", "chat_id", "or[int,str]|req"),
    (
        "setChatDescription",
        "description",
        "str[min_len=0 max_len=255 default=- one_of=- const=-]|opt",
    ),
    ("pinChatMessage", "business_connection_id", "str|opt"),
    ("pinChatMessage", "chat_id", "or[int,str]|req"),
    ("pinChatMessage", "message_id", "int|req"),
    ("pinChatMessage", "disable_notification", "bool|opt"),
    ("unpinChatMessage", "business_connection_id", "str|opt"),
    ("unpinChatMessage", "chat_id", "or[int,str]|req"),
    ("unpinChatMessage", "message_id", "int|opt"),
    ("unpinAllChatMessages", "chat_id", "or[int,str]|req"),
    ("leaveChat", "chat_id", "or[int,str]|req"),
    ("getChat", "chat_id", "or[int,str]|req"),
    ("getChatAdministrators", "chat_id", "or[int,str]|req"),
    ("getChatAdministrators", "return_bots", "bool|opt"),
    ("getChatMemberCount", "chat_id", "or[int,str]|req"),
    ("getChatMember", "chat_id", "or[int,str]|req"),
    ("getChatMember", "user_id", "int|req"),
    ("getUserPersonalChatMessages", "user_id", "int|req"),
    ("getUserPersonalChatMessages", "limit", "int|req"),
    ("setChatStickerSet", "chat_id", "or[int,str]|req"),
    ("setChatStickerSet", "sticker_set_name", "str|req"),
    ("deleteChatStickerSet", "chat_id", "or[int,str]|req"),
    ("createForumTopic", "chat_id", "or[int,str]|req"),
    (
        "createForumTopic",
        "name",
        "str[min_len=1 max_len=128 default=- one_of=- const=-]|req",
    ),
    (
        "createForumTopic",
        "icon_color",
        "int[min=- max=- default=- literals=7322096,16766590,13338331,9367192,16749490,16478047]|opt",
    ),
    ("createForumTopic", "icon_custom_emoji_id", "str|opt"),
    ("editForumTopic", "chat_id", "or[int,str]|req"),
    ("editForumTopic", "message_thread_id", "int|req"),
    (
        "editForumTopic",
        "name",
        "str[min_len=0 max_len=128 default=- one_of=- const=-]|opt",
    ),
    ("editForumTopic", "icon_custom_emoji_id", "str|opt"),
    ("closeForumTopic", "chat_id", "or[int,str]|req"),
    ("closeForumTopic", "message_thread_id", "int|req"),
    ("reopenForumTopic", "chat_id", "or[int,str]|req"),
    ("reopenForumTopic", "message_thread_id", "int|req"),
    ("deleteForumTopic", "chat_id", "or[int,str]|req"),
    ("deleteForumTopic", "message_thread_id", "int|req"),
    ("unpinAllForumTopicMessages", "chat_id", "or[int,str]|req"),
    ("unpinAllForumTopicMessages", "message_thread_id", "int|req"),
    ("editGeneralForumTopic", "chat_id", "or[int,str]|req"),
    (
        "editGeneralForumTopic",
        "name",
        "str[min_len=1 max_len=128 default=- one_of=- const=-]|req",
    ),
    ("closeGeneralForumTopic", "chat_id", "or[int,str]|req"),
    ("reopenGeneralForumTopic", "chat_id", "or[int,str]|req"),
    ("hideGeneralForumTopic", "chat_id", "or[int,str]|req"),
    ("unhideGeneralForumTopic", "chat_id", "or[int,str]|req"),
    (
        "unpinAllGeneralForumTopicMessages",
        "chat_id",
        "or[int,str]|req",
    ),
    ("answerCallbackQuery", "callback_query_id", "str|req"),
    (
        "answerCallbackQuery",
        "text",
        "str[min_len=0 max_len=200 default=- one_of=- const=-]|opt",
    ),
    (
        "answerCallbackQuery",
        "show_alert",
        "bool[const=- default=false]|opt",
    ),
    ("answerCallbackQuery", "url", "str|opt"),
    (
        "answerCallbackQuery",
        "cache_time",
        "int[min=- max=- default=0 literals=-]|opt",
    ),
    ("answerWidgetQuery", "widget_query_id", "str|req"),
    ("answerWidgetQuery", "data", "str|opt"),
    ("answerGuestQuery", "guest_query_id", "str|req"),
    ("answerGuestQuery", "result", "ref:InlineQueryResult|req"),
    ("getUserChatBoosts", "chat_id", "or[int,str]|req"),
    ("getUserChatBoosts", "user_id", "int|req"),
    ("getBusinessConnection", "business_connection_id", "str|req"),
    ("getManagedBotToken", "user_id", "int|req"),
    ("replaceManagedBotToken", "user_id", "int|req"),
    ("getManagedBotAccessSettings", "user_id", "int|req"),
    ("setManagedBotAccessSettings", "user_id", "int|req"),
    (
        "setManagedBotAccessSettings",
        "is_access_restricted",
        "bool|req",
    ),
    (
        "setManagedBotAccessSettings",
        "added_user_ids",
        "array<int>|opt",
    ),
    ("setMySettings", "supports_inline_queries", "bool|opt"),
    ("setMySettings", "inline_query_placeholder", "str|opt"),
    ("setMySettings", "needs_inline_query_location", "bool|opt"),
    (
        "setMySettings",
        "inline_feedback_share_denominator",
        "int[min=- max=- default=- literals=1,10,100,1000]|opt",
    ),
    ("setMySettings", "can_join_groups", "bool|opt"),
    ("setMySettings", "can_read_all_group_messages", "bool|opt"),
    ("setMySettings", "can_connect_to_business", "bool|opt"),
    ("setMySettings", "can_manage_bots", "bool|opt"),
    ("setMySettings", "supports_guest_queries", "bool|opt"),
    ("setMySettings", "supports_join_request_queries", "bool|opt"),
    ("setMySettings", "has_topics_enabled", "bool|opt"),
    ("setMySettings", "allows_users_to_create_topics", "bool|opt"),
    ("setMySettings", "has_topic_sidebar", "bool|opt"),
    ("setMySettings", "can_communicate_with_bots", "bool|opt"),
    (
        "setMySettings",
        "callback_query_mode",
        "str[min_len=- max_len=- default=- one_of=s7:default|s4:auto|s6:inline const=-]|opt",
    ),
    ("setMyCommands", "commands", "array<ref:BotCommand>|req"),
    ("setMyCommands", "scope", "ref:BotCommandScope|opt"),
    ("setMyCommands", "language_code", "str|opt"),
    ("deleteMyCommands", "scope", "ref:BotCommandScope|opt"),
    ("deleteMyCommands", "language_code", "str|opt"),
    ("getMyCommands", "scope", "ref:BotCommandScope|opt"),
    ("getMyCommands", "language_code", "str|opt"),
    (
        "setMyName",
        "name",
        "str[min_len=0 max_len=64 default=- one_of=- const=-]|opt",
    ),
    ("setMyName", "language_code", "str|opt"),
    ("getMyName", "language_code", "str|opt"),
    (
        "setMyDescription",
        "description",
        "str[min_len=0 max_len=512 default=- one_of=- const=-]|opt",
    ),
    ("setMyDescription", "language_code", "str|opt"),
    ("getMyDescription", "language_code", "str|opt"),
    (
        "setMyShortDescription",
        "short_description",
        "str[min_len=0 max_len=120 default=- one_of=- const=-]|opt",
    ),
    ("setMyShortDescription", "language_code", "str|opt"),
    ("getMyShortDescription", "language_code", "str|opt"),
    ("setMyProfilePhoto", "photo", "ref:InputProfilePhoto|req"),
    ("setChatMenuButton", "chat_id", "int|opt"),
    ("setChatMenuButton", "menu_button", "ref:MenuButton|opt"),
    ("getChatMenuButton", "chat_id", "int|opt"),
    (
        "setMyDefaultAdministratorRights",
        "rights",
        "ref:ChatAdministratorRights|opt",
    ),
    (
        "setMyDefaultAdministratorRights",
        "for_channels",
        "bool|opt",
    ),
    (
        "getMyDefaultAdministratorRights",
        "for_channels",
        "bool|opt",
    ),
    ("sendGift", "user_id", "int|opt"),
    ("sendGift", "chat_id", "or[int,str]|opt"),
    ("sendGift", "gift_id", "str|req"),
    ("sendGift", "pay_for_upgrade", "bool|opt"),
    (
        "sendGift",
        "text",
        "str[min_len=0 max_len=128 default=- one_of=- const=-]|opt",
    ),
    ("sendGift", "text_parse_mode", "str|opt"),
    ("sendGift", "text_entities", "array<ref:MessageEntity>|opt"),
    ("giftPremiumSubscription", "user_id", "int|req"),
    (
        "giftPremiumSubscription",
        "month_count",
        "int[min=- max=- default=- literals=3,6,12]|req",
    ),
    ("giftPremiumSubscription", "star_count", "int|req"),
    (
        "giftPremiumSubscription",
        "text",
        "str[min_len=0 max_len=128 default=- one_of=- const=-]|opt",
    ),
    ("giftPremiumSubscription", "text_parse_mode", "str|opt"),
    (
        "giftPremiumSubscription",
        "text_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("verifyUser", "user_id", "int|req"),
    (
        "verifyUser",
        "custom_description",
        "str[min_len=0 max_len=70 default=- one_of=- const=-]|opt",
    ),
    ("verifyUser", "custom_description_parse_mode", "str|opt"),
    (
        "verifyUser",
        "custom_description_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("verifyChat", "chat_id", "or[int,str]|req"),
    (
        "verifyChat",
        "custom_description",
        "str[min_len=0 max_len=70 default=- one_of=- const=-]|opt",
    ),
    ("verifyChat", "custom_description_parse_mode", "str|opt"),
    (
        "verifyChat",
        "custom_description_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("removeUserVerification", "user_id", "int|req"),
    ("removeChatVerification", "chat_id", "or[int,str]|req"),
    ("readBusinessMessage", "business_connection_id", "str|req"),
    ("readBusinessMessage", "chat_id", "int|req"),
    ("readBusinessMessage", "message_id", "int|req"),
    (
        "deleteBusinessMessages",
        "business_connection_id",
        "str|req",
    ),
    ("deleteBusinessMessages", "message_ids", "array<int>|req"),
    (
        "setBusinessAccountName",
        "business_connection_id",
        "str|req",
    ),
    (
        "setBusinessAccountName",
        "first_name",
        "str[min_len=1 max_len=64 default=- one_of=- const=-]|req",
    ),
    (
        "setBusinessAccountName",
        "last_name",
        "str[min_len=0 max_len=64 default=- one_of=- const=-]|opt",
    ),
    (
        "setBusinessAccountUsername",
        "business_connection_id",
        "str|req",
    ),
    (
        "setBusinessAccountUsername",
        "username",
        "str[min_len=0 max_len=32 default=- one_of=- const=-]|opt",
    ),
    ("setBusinessAccountBio", "business_connection_id", "str|req"),
    (
        "setBusinessAccountBio",
        "bio",
        "str[min_len=0 max_len=140 default=- one_of=- const=-]|opt",
    ),
    (
        "setBusinessAccountProfilePhoto",
        "business_connection_id",
        "str|req",
    ),
    (
        "setBusinessAccountProfilePhoto",
        "photo",
        "ref:InputProfilePhoto|req",
    ),
    ("setBusinessAccountProfilePhoto", "is_public", "bool|opt"),
    (
        "removeBusinessAccountProfilePhoto",
        "business_connection_id",
        "str|req",
    ),
    ("removeBusinessAccountProfilePhoto", "is_public", "bool|opt"),
    (
        "setBusinessAccountGiftSettings",
        "business_connection_id",
        "str|req",
    ),
    (
        "setBusinessAccountGiftSettings",
        "show_gift_button",
        "bool|req",
    ),
    (
        "setBusinessAccountGiftSettings",
        "accepted_gift_types",
        "ref:AcceptedGiftTypes|req",
    ),
    (
        "getBusinessAccountStarBalance",
        "business_connection_id",
        "str|req",
    ),
    (
        "transferBusinessAccountStars",
        "business_connection_id",
        "str|req",
    ),
    ("transferBusinessAccountStars", "star_count", "int|req"),
    (
        "getBusinessAccountGifts",
        "business_connection_id",
        "str|req",
    ),
    ("getBusinessAccountGifts", "exclude_unsaved", "bool|opt"),
    ("getBusinessAccountGifts", "exclude_saved", "bool|opt"),
    ("getBusinessAccountGifts", "exclude_unlimited", "bool|opt"),
    (
        "getBusinessAccountGifts",
        "exclude_limited_upgradable",
        "bool|opt",
    ),
    (
        "getBusinessAccountGifts",
        "exclude_limited_non_upgradable",
        "bool|opt",
    ),
    ("getBusinessAccountGifts", "exclude_unique", "bool|opt"),
    (
        "getBusinessAccountGifts",
        "exclude_from_blockchain",
        "bool|opt",
    ),
    ("getBusinessAccountGifts", "sort_by_price", "bool|opt"),
    ("getBusinessAccountGifts", "offset", "str|opt"),
    (
        "getBusinessAccountGifts",
        "limit",
        "int[min=- max=- default=100 literals=-]|opt",
    ),
    ("getUserGifts", "user_id", "int|req"),
    ("getUserGifts", "exclude_unlimited", "bool|opt"),
    ("getUserGifts", "exclude_limited_upgradable", "bool|opt"),
    ("getUserGifts", "exclude_limited_non_upgradable", "bool|opt"),
    ("getUserGifts", "exclude_from_blockchain", "bool|opt"),
    ("getUserGifts", "exclude_unique", "bool|opt"),
    ("getUserGifts", "sort_by_price", "bool|opt"),
    ("getUserGifts", "offset", "str|opt"),
    (
        "getUserGifts",
        "limit",
        "int[min=- max=- default=100 literals=-]|opt",
    ),
    ("getChatGifts", "chat_id", "or[int,str]|req"),
    ("getChatGifts", "exclude_unsaved", "bool|opt"),
    ("getChatGifts", "exclude_saved", "bool|opt"),
    ("getChatGifts", "exclude_unlimited", "bool|opt"),
    ("getChatGifts", "exclude_limited_upgradable", "bool|opt"),
    ("getChatGifts", "exclude_limited_non_upgradable", "bool|opt"),
    ("getChatGifts", "exclude_from_blockchain", "bool|opt"),
    ("getChatGifts", "exclude_unique", "bool|opt"),
    ("getChatGifts", "sort_by_price", "bool|opt"),
    ("getChatGifts", "offset", "str|opt"),
    (
        "getChatGifts",
        "limit",
        "int[min=- max=- default=100 literals=-]|opt",
    ),
    ("getUniqueGift", "name", "str|req"),
    ("convertGiftToStars", "business_connection_id", "str|req"),
    ("convertGiftToStars", "owned_gift_id", "str|req"),
    ("upgradeGift", "business_connection_id", "str|req"),
    ("upgradeGift", "owned_gift_id", "str|req"),
    ("upgradeGift", "keep_original_details", "bool|opt"),
    ("upgradeGift", "star_count", "int|opt"),
    ("transferGift", "business_connection_id", "str|req"),
    ("transferGift", "owned_gift_id", "str|req"),
    ("transferGift", "new_owner_chat_id", "int|req"),
    ("transferGift", "star_count", "int|opt"),
    (
        "deleteBusinessAccountGift",
        "business_connection_id",
        "str|req",
    ),
    ("deleteBusinessAccountGift", "owned_gift_id", "str|req"),
    ("postStory", "business_connection_id", "str|req"),
    ("postStory", "content", "ref:InputStoryContent|req"),
    (
        "postStory",
        "active_period",
        "int[min=- max=- default=- literals=86400]|req",
    ),
    (
        "postStory",
        "caption",
        "str[min_len=0 max_len=2048 default=- one_of=- const=-]|opt",
    ),
    ("postStory", "parse_mode", "str|opt"),
    (
        "postStory",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("postStory", "areas", "array<ref:StoryArea>|opt"),
    ("postStory", "post_to_chat_page", "bool|opt"),
    ("postStory", "protect_content", "bool|opt"),
    ("repostStory", "business_connection_id", "str|req"),
    ("repostStory", "from_chat_id", "int|req"),
    ("repostStory", "from_story_id", "int|req"),
    (
        "repostStory",
        "active_period",
        "int[min=- max=- default=- literals=86400]|req",
    ),
    ("repostStory", "post_to_chat_page", "bool|opt"),
    ("repostStory", "protect_content", "bool|opt"),
    ("editStory", "business_connection_id", "str|req"),
    ("editStory", "story_id", "int|req"),
    ("editStory", "content", "ref:InputStoryContent|req"),
    (
        "editStory",
        "caption",
        "str[min_len=0 max_len=2048 default=- one_of=- const=-]|opt",
    ),
    ("editStory", "parse_mode", "str|opt"),
    (
        "editStory",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("editStory", "areas", "array<ref:StoryArea>|opt"),
    ("deleteStory", "business_connection_id", "str|req"),
    ("deleteStory", "story_id", "int|req"),
    ("answerWebAppQuery", "web_app_query_id", "str|req"),
    ("answerWebAppQuery", "result", "ref:InlineQueryResult|req"),
    ("savePreparedInlineMessage", "user_id", "int|req"),
    (
        "savePreparedInlineMessage",
        "result",
        "ref:InlineQueryResult|req",
    ),
    ("savePreparedInlineMessage", "allow_user_chats", "bool|opt"),
    ("savePreparedInlineMessage", "allow_bot_chats", "bool|opt"),
    ("savePreparedInlineMessage", "allow_group_chats", "bool|opt"),
    (
        "savePreparedInlineMessage",
        "allow_channel_chats",
        "bool|opt",
    ),
    ("savePreparedKeyboardButton", "user_id", "int|req"),
    (
        "savePreparedKeyboardButton",
        "button",
        "ref:KeyboardButton|req",
    ),
    ("editMessageText", "business_connection_id", "str|opt"),
    ("editMessageText", "chat_id", "or[int,str]|opt"),
    ("editMessageText", "message_id", "int|opt"),
    ("editMessageText", "inline_message_id", "str|opt"),
    (
        "editMessageText",
        "text",
        "str[min_len=1 max_len=4096 default=- one_of=- const=-]|opt",
    ),
    ("editMessageText", "parse_mode", "str|opt"),
    (
        "editMessageText",
        "entities",
        "array<ref:MessageEntity>|opt",
    ),
    (
        "editMessageText",
        "link_preview_options",
        "ref:LinkPreviewOptions|opt",
    ),
    (
        "editMessageText",
        "rich_message",
        "ref:InputRichMessage|opt",
    ),
    (
        "editMessageText",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    ("editMessageCaption", "business_connection_id", "str|opt"),
    ("editMessageCaption", "chat_id", "or[int,str]|opt"),
    ("editMessageCaption", "message_id", "int|opt"),
    ("editMessageCaption", "inline_message_id", "str|opt"),
    (
        "editMessageCaption",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("editMessageCaption", "parse_mode", "str|opt"),
    (
        "editMessageCaption",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    ("editMessageCaption", "show_caption_above_media", "bool|opt"),
    (
        "editMessageCaption",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    ("editMessageMedia", "business_connection_id", "str|opt"),
    ("editMessageMedia", "chat_id", "or[int,str]|opt"),
    ("editMessageMedia", "message_id", "int|opt"),
    ("editMessageMedia", "inline_message_id", "str|opt"),
    ("editMessageMedia", "media", "ref:InputMedia|req"),
    (
        "editMessageMedia",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    (
        "editMessageLiveLocation",
        "business_connection_id",
        "str|opt",
    ),
    ("editMessageLiveLocation", "chat_id", "or[int,str]|opt"),
    ("editMessageLiveLocation", "message_id", "int|opt"),
    ("editMessageLiveLocation", "inline_message_id", "str|opt"),
    ("editMessageLiveLocation", "latitude", "float|req"),
    ("editMessageLiveLocation", "longitude", "float|req"),
    ("editMessageLiveLocation", "live_period", "int|opt"),
    (
        "editMessageLiveLocation",
        "horizontal_accuracy",
        "float|opt",
    ),
    ("editMessageLiveLocation", "heading", "int|opt"),
    (
        "editMessageLiveLocation",
        "proximity_alert_radius",
        "int|opt",
    ),
    (
        "editMessageLiveLocation",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    (
        "stopMessageLiveLocation",
        "business_connection_id",
        "str|opt",
    ),
    ("stopMessageLiveLocation", "chat_id", "or[int,str]|opt"),
    ("stopMessageLiveLocation", "message_id", "int|opt"),
    ("stopMessageLiveLocation", "inline_message_id", "str|opt"),
    (
        "stopMessageLiveLocation",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    ("editMessageChecklist", "business_connection_id", "str|req"),
    ("editMessageChecklist", "chat_id", "or[int,str]|req"),
    ("editMessageChecklist", "message_id", "int|req"),
    (
        "editMessageChecklist",
        "checklist",
        "ref:InputChecklist|req",
    ),
    (
        "editMessageChecklist",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    ("editMessageWidgetData", "chat_id", "or[int,str]|opt"),
    ("editMessageWidgetData", "message_id", "int|opt"),
    ("editMessageWidgetData", "inline_message_id", "str|opt"),
    ("editMessageWidgetData", "public_data", "str|opt"),
    ("editMessageWidgetData", "chat_data", "str|opt"),
    ("editSharedWidgetData", "widget_id", "str|req"),
    ("editSharedWidgetData", "public_data", "str|req"),
    ("editSharedWidgetData", "cache_time", "int|opt"),
    (
        "editMessageReplyMarkup",
        "business_connection_id",
        "str|opt",
    ),
    ("editMessageReplyMarkup", "chat_id", "or[int,str]|opt"),
    ("editMessageReplyMarkup", "message_id", "int|opt"),
    ("editMessageReplyMarkup", "inline_message_id", "str|opt"),
    (
        "editMessageReplyMarkup",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    ("stopPoll", "business_connection_id", "str|opt"),
    ("stopPoll", "chat_id", "or[int,str]|req"),
    ("stopPoll", "message_id", "int|req"),
    ("stopPoll", "reply_markup", "ref:InlineKeyboardMarkup|opt"),
    ("editEphemeralMessageText", "chat_id", "or[int,str]|req"),
    ("editEphemeralMessageText", "receiver_user_id", "int|req"),
    (
        "editEphemeralMessageText",
        "ephemeral_message_id",
        "int|req",
    ),
    (
        "editEphemeralMessageText",
        "text",
        "str[min_len=1 max_len=4096 default=- one_of=- const=-]|opt",
    ),
    ("editEphemeralMessageText", "parse_mode", "str|opt"),
    (
        "editEphemeralMessageText",
        "entities",
        "array<ref:MessageEntity>|opt",
    ),
    (
        "editEphemeralMessageText",
        "rich_message",
        "ref:InputRichMessage|opt",
    ),
    (
        "editEphemeralMessageText",
        "link_preview_options",
        "ref:LinkPreviewOptions|opt",
    ),
    (
        "editEphemeralMessageText",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    ("editEphemeralMessageMedia", "chat_id", "or[int,str]|req"),
    ("editEphemeralMessageMedia", "receiver_user_id", "int|req"),
    (
        "editEphemeralMessageMedia",
        "ephemeral_message_id",
        "int|req",
    ),
    ("editEphemeralMessageMedia", "media", "ref:InputMedia|req"),
    (
        "editEphemeralMessageMedia",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    ("editEphemeralMessageCaption", "chat_id", "or[int,str]|req"),
    ("editEphemeralMessageCaption", "receiver_user_id", "int|req"),
    (
        "editEphemeralMessageCaption",
        "ephemeral_message_id",
        "int|req",
    ),
    (
        "editEphemeralMessageCaption",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]|opt",
    ),
    ("editEphemeralMessageCaption", "parse_mode", "str|opt"),
    (
        "editEphemeralMessageCaption",
        "caption_entities",
        "array<ref:MessageEntity>|opt",
    ),
    (
        "editEphemeralMessageCaption",
        "show_caption_above_media",
        "bool|opt",
    ),
    (
        "editEphemeralMessageCaption",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    (
        "editEphemeralMessageReplyMarkup",
        "chat_id",
        "or[int,str]|req",
    ),
    (
        "editEphemeralMessageReplyMarkup",
        "receiver_user_id",
        "int|req",
    ),
    (
        "editEphemeralMessageReplyMarkup",
        "ephemeral_message_id",
        "int|req",
    ),
    (
        "editEphemeralMessageReplyMarkup",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    ("approveSuggestedPost", "chat_id", "int|req"),
    ("approveSuggestedPost", "message_id", "int|req"),
    ("approveSuggestedPost", "send_date", "int|opt"),
    ("declineSuggestedPost", "chat_id", "int|req"),
    ("declineSuggestedPost", "message_id", "int|req"),
    (
        "declineSuggestedPost",
        "comment",
        "str[min_len=0 max_len=128 default=- one_of=- const=-]|opt",
    ),
    ("deleteMessage", "chat_id", "or[int,str]|req"),
    ("deleteMessage", "message_id", "int|req"),
    ("deleteMessages", "chat_id", "or[int,str]|req"),
    ("deleteMessages", "message_ids", "array<int>|req"),
    ("deleteEphemeralMessage", "chat_id", "or[int,str]|req"),
    ("deleteEphemeralMessage", "receiver_user_id", "int|req"),
    ("deleteEphemeralMessage", "ephemeral_message_id", "int|req"),
    ("deleteMessageReaction", "chat_id", "or[int,str]|req"),
    ("deleteMessageReaction", "message_id", "int|req"),
    ("deleteMessageReaction", "user_id", "int|opt"),
    ("deleteMessageReaction", "actor_chat_id", "int|opt"),
    ("deleteAllMessageReactions", "chat_id", "or[int,str]|req"),
    ("deleteAllMessageReactions", "user_id", "int|opt"),
    ("deleteAllMessageReactions", "actor_chat_id", "int|opt"),
    ("sendSticker", "business_connection_id", "str|opt"),
    ("sendSticker", "chat_id", "or[int,str]|opt"),
    ("sendSticker", "message_thread_id", "int|opt"),
    ("sendSticker", "direct_messages_topic_id", "int|opt"),
    (
        "sendSticker",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    ("sendSticker", "sticker", "or[ref:InputFile,str]|req"),
    ("sendSticker", "emoji", "str|opt"),
    ("sendSticker", "disable_notification", "bool|opt"),
    ("sendSticker", "protect_content", "bool|opt"),
    ("sendSticker", "allow_paid_broadcast", "bool|opt"),
    ("sendSticker", "message_effect_id", "str|opt"),
    (
        "sendSticker",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("sendSticker", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendSticker",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("getStickerSet", "name", "str|req"),
    (
        "getCustomEmojiStickers",
        "custom_emoji_ids",
        "array<str>|req",
    ),
    ("uploadStickerFile", "user_id", "int|req"),
    ("uploadStickerFile", "sticker", "ref:InputFile|req"),
    (
        "uploadStickerFile",
        "sticker_format",
        "str[min_len=- max_len=- default=- one_of=s6:static|s8:animated|s5:video const=-]|req",
    ),
    ("createNewStickerSet", "user_id", "int|req"),
    (
        "createNewStickerSet",
        "name",
        "str[min_len=1 max_len=64 default=- one_of=- const=-]|req",
    ),
    (
        "createNewStickerSet",
        "title",
        "str[min_len=1 max_len=64 default=- one_of=- const=-]|req",
    ),
    (
        "createNewStickerSet",
        "stickers",
        "array<ref:InputSticker>|req",
    ),
    (
        "createNewStickerSet",
        "sticker_type",
        "str[min_len=- max_len=- default=s7:regular one_of=s7:regular|s4:mask|s12:custom_emoji const=-]|opt",
    ),
    ("createNewStickerSet", "needs_repainting", "bool|opt"),
    ("addStickerToSet", "user_id", "int|req"),
    ("addStickerToSet", "name", "str|req"),
    ("addStickerToSet", "sticker", "ref:InputSticker|req"),
    ("setStickerPositionInSet", "sticker", "str|req"),
    ("setStickerPositionInSet", "position", "int|req"),
    ("deleteStickerFromSet", "sticker", "str|req"),
    ("replaceStickerInSet", "user_id", "int|req"),
    ("replaceStickerInSet", "name", "str|req"),
    ("replaceStickerInSet", "old_sticker", "str|req"),
    ("replaceStickerInSet", "sticker", "ref:InputSticker|req"),
    ("setStickerEmojiList", "sticker", "str|req"),
    ("setStickerEmojiList", "emoji_list", "array<str>|req"),
    ("setStickerKeywords", "sticker", "str|req"),
    ("setStickerKeywords", "keywords", "array<str>|opt"),
    ("setStickerMaskPosition", "sticker", "str|req"),
    (
        "setStickerMaskPosition",
        "mask_position",
        "ref:MaskPosition|opt",
    ),
    ("setStickerSetTitle", "name", "str|req"),
    (
        "setStickerSetTitle",
        "title",
        "str[min_len=1 max_len=64 default=- one_of=- const=-]|req",
    ),
    ("setStickerSetThumbnail", "name", "str|req"),
    ("setStickerSetThumbnail", "user_id", "int|req"),
    (
        "setStickerSetThumbnail",
        "thumbnail",
        "or[ref:InputFile,str]|opt",
    ),
    (
        "setStickerSetThumbnail",
        "format",
        "str[min_len=- max_len=- default=- one_of=s6:static|s8:animated|s5:video const=-]|req",
    ),
    ("setCustomEmojiStickerSetThumbnail", "name", "str|req"),
    (
        "setCustomEmojiStickerSetThumbnail",
        "custom_emoji_id",
        "str|opt",
    ),
    ("deleteStickerSet", "name", "str|req"),
    ("sendRichMessage", "business_connection_id", "str|opt"),
    ("sendRichMessage", "chat_id", "or[int,str]|opt"),
    ("sendRichMessage", "message_thread_id", "int|opt"),
    ("sendRichMessage", "direct_messages_topic_id", "int|opt"),
    (
        "sendRichMessage",
        "ephemeral_message_parameters",
        "ref:EphemeralMessageParameters|opt",
    ),
    (
        "sendRichMessage",
        "rich_message",
        "ref:InputRichMessage|req",
    ),
    ("sendRichMessage", "disable_notification", "bool|opt"),
    ("sendRichMessage", "protect_content", "bool|opt"),
    ("sendRichMessage", "allow_paid_broadcast", "bool|opt"),
    ("sendRichMessage", "message_effect_id", "str|opt"),
    (
        "sendRichMessage",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    (
        "sendRichMessage",
        "reply_parameters",
        "ref:ReplyParameters|opt",
    ),
    (
        "sendRichMessage",
        "reply_markup",
        "or[ref:InlineKeyboardMarkup,ref:ReplyKeyboardMarkup,ref:ReplyKeyboardRemove,ref:ForceReply]|opt",
    ),
    ("sendRichMessageDraft", "chat_id", "int|req"),
    ("sendRichMessageDraft", "message_thread_id", "int|opt"),
    ("sendRichMessageDraft", "draft_id", "int|req"),
    (
        "sendRichMessageDraft",
        "rich_message",
        "ref:InputRichMessage|req",
    ),
    ("sendRichMessageDraft", "can_stop", "bool|opt"),
    ("sendRichMessageDraft", "keep_on_stop", "bool|opt"),
    ("answerInlineQuery", "inline_query_id", "str|req"),
    (
        "answerInlineQuery",
        "results",
        "array<ref:InlineQueryResult>|req",
    ),
    (
        "answerInlineQuery",
        "cache_time",
        "int[min=- max=- default=300 literals=-]|opt",
    ),
    ("answerInlineQuery", "is_personal", "bool|opt"),
    ("answerInlineQuery", "next_offset", "str|opt"),
    (
        "answerInlineQuery",
        "button",
        "ref:InlineQueryResultsButton|opt",
    ),
    ("sendInvoice", "chat_id", "or[int,str]|req"),
    ("sendInvoice", "message_thread_id", "int|opt"),
    ("sendInvoice", "direct_messages_topic_id", "int|opt"),
    (
        "sendInvoice",
        "title",
        "str[min_len=1 max_len=32 default=- one_of=- const=-]|req",
    ),
    (
        "sendInvoice",
        "description",
        "str[min_len=1 max_len=255 default=- one_of=- const=-]|req",
    ),
    ("sendInvoice", "payload", "str|req"),
    ("sendInvoice", "provider_token", "str|opt"),
    ("sendInvoice", "currency", "str|req"),
    ("sendInvoice", "prices", "array<ref:LabeledPrice>|req"),
    (
        "sendInvoice",
        "max_tip_amount",
        "int[min=- max=- default=0 literals=-]|opt",
    ),
    ("sendInvoice", "suggested_tip_amounts", "array<int>|opt"),
    ("sendInvoice", "start_parameter", "str|opt"),
    ("sendInvoice", "provider_data", "str|opt"),
    ("sendInvoice", "photo_url", "str|opt"),
    ("sendInvoice", "photo_size", "int|opt"),
    ("sendInvoice", "photo_width", "int|opt"),
    ("sendInvoice", "photo_height", "int|opt"),
    ("sendInvoice", "need_name", "bool|opt"),
    ("sendInvoice", "need_phone_number", "bool|opt"),
    ("sendInvoice", "need_email", "bool|opt"),
    ("sendInvoice", "need_shipping_address", "bool|opt"),
    ("sendInvoice", "send_phone_number_to_provider", "bool|opt"),
    ("sendInvoice", "send_email_to_provider", "bool|opt"),
    ("sendInvoice", "is_flexible", "bool|opt"),
    ("sendInvoice", "disable_notification", "bool|opt"),
    ("sendInvoice", "protect_content", "bool|opt"),
    ("sendInvoice", "allow_paid_broadcast", "bool|opt"),
    ("sendInvoice", "message_effect_id", "str|opt"),
    (
        "sendInvoice",
        "suggested_post_parameters",
        "ref:SuggestedPostParameters|opt",
    ),
    ("sendInvoice", "reply_parameters", "ref:ReplyParameters|opt"),
    (
        "sendInvoice",
        "reply_markup",
        "ref:InlineKeyboardMarkup|opt",
    ),
    ("createInvoiceLink", "business_connection_id", "str|opt"),
    (
        "createInvoiceLink",
        "title",
        "str[min_len=1 max_len=32 default=- one_of=- const=-]|req",
    ),
    (
        "createInvoiceLink",
        "description",
        "str[min_len=1 max_len=255 default=- one_of=- const=-]|req",
    ),
    ("createInvoiceLink", "payload", "str|req"),
    ("createInvoiceLink", "provider_token", "str|opt"),
    ("createInvoiceLink", "currency", "str|req"),
    ("createInvoiceLink", "prices", "array<ref:LabeledPrice>|req"),
    ("createInvoiceLink", "subscription_period", "int|opt"),
    (
        "createInvoiceLink",
        "max_tip_amount",
        "int[min=- max=- default=0 literals=-]|opt",
    ),
    (
        "createInvoiceLink",
        "suggested_tip_amounts",
        "array<int>|opt",
    ),
    ("createInvoiceLink", "provider_data", "str|opt"),
    ("createInvoiceLink", "photo_url", "str|opt"),
    ("createInvoiceLink", "photo_size", "int|opt"),
    ("createInvoiceLink", "photo_width", "int|opt"),
    ("createInvoiceLink", "photo_height", "int|opt"),
    ("createInvoiceLink", "need_name", "bool|opt"),
    ("createInvoiceLink", "need_phone_number", "bool|opt"),
    ("createInvoiceLink", "need_email", "bool|opt"),
    ("createInvoiceLink", "need_shipping_address", "bool|opt"),
    (
        "createInvoiceLink",
        "send_phone_number_to_provider",
        "bool|opt",
    ),
    ("createInvoiceLink", "send_email_to_provider", "bool|opt"),
    ("createInvoiceLink", "is_flexible", "bool|opt"),
    ("answerShippingQuery", "shipping_query_id", "str|req"),
    ("answerShippingQuery", "ok", "bool|req"),
    (
        "answerShippingQuery",
        "shipping_options",
        "array<ref:ShippingOption>|opt",
    ),
    ("answerShippingQuery", "error_message", "str|opt"),
    ("answerPreCheckoutQuery", "pre_checkout_query_id", "str|req"),
    ("answerPreCheckoutQuery", "ok", "bool|req"),
    ("answerPreCheckoutQuery", "error_message", "str|opt"),
    ("getStarTransactions", "offset", "int|opt"),
    (
        "getStarTransactions",
        "limit",
        "int[min=1 max=100 default=100 literals=-]|opt",
    ),
    ("refundStarPayment", "user_id", "int|req"),
    ("refundStarPayment", "telegram_payment_charge_id", "str|req"),
    ("editUserStarSubscription", "user_id", "int|req"),
    (
        "editUserStarSubscription",
        "telegram_payment_charge_id",
        "str|req",
    ),
    ("editUserStarSubscription", "is_canceled", "bool|req"),
    ("setPassportDataErrors", "user_id", "int|req"),
    (
        "setPassportDataErrors",
        "errors",
        "array<ref:PassportElementError>|req",
    ),
    ("sendGame", "business_connection_id", "str|opt"),
    ("sendGame", "chat_id", "or[int,str]|req"),
    ("sendGame", "message_thread_id", "int|opt"),
    ("sendGame", "game_short_name", "str|req"),
    ("sendGame", "disable_notification", "bool|opt"),
    ("sendGame", "protect_content", "bool|opt"),
    ("sendGame", "allow_paid_broadcast", "bool|opt"),
    ("sendGame", "message_effect_id", "str|opt"),
    ("sendGame", "reply_parameters", "ref:ReplyParameters|opt"),
    ("sendGame", "reply_markup", "ref:InlineKeyboardMarkup|opt"),
    ("setGameScore", "user_id", "int|req"),
    ("setGameScore", "score", "int|req"),
    ("setGameScore", "force", "bool|opt"),
    ("setGameScore", "disable_edit_message", "bool|opt"),
    ("setGameScore", "chat_id", "int|opt"),
    ("setGameScore", "message_id", "int|opt"),
    ("setGameScore", "inline_message_id", "str|opt"),
    ("getGameHighScores", "user_id", "int|req"),
    ("getGameHighScores", "chat_id", "int|opt"),
    ("getGameHighScores", "message_id", "int|opt"),
    ("getGameHighScores", "inline_message_id", "str|opt"),
];

/// Pinned return signatures for every method in the pinned IR.
pub const RETURN_PARAM_PINS: &[(&str, &str)] = &[
    ("getUpdates", "array<ref:Update>"),
    ("setWebhook", "bool[const=true default=-]"),
    ("deleteWebhook", "bool[const=true default=-]"),
    ("getWebhookInfo", "ref:WebhookInfo"),
    ("getMe", "ref:BotFullInfo"),
    ("logOut", "bool[const=true default=-]"),
    ("close", "bool[const=true default=-]"),
    ("sendMessage", "ref:Message"),
    ("forwardMessage", "ref:Message"),
    ("forwardMessages", "array<ref:MessageId>"),
    ("copyMessage", "ref:MessageId"),
    ("copyMessages", "array<ref:MessageId>"),
    ("sendPhoto", "ref:Message"),
    ("sendLivePhoto", "ref:Message"),
    ("sendAudio", "ref:Message"),
    ("sendDocument", "ref:Message"),
    ("sendVideo", "ref:Message"),
    ("sendAnimation", "ref:Message"),
    ("sendVoice", "ref:Message"),
    ("sendVideoNote", "ref:Message"),
    ("sendWidget", "ref:Message"),
    ("sendSharedWidget", "ref:Message"),
    ("sendPaidMedia", "ref:Message"),
    ("sendMediaGroup", "array<ref:Message>"),
    ("sendLocation", "ref:Message"),
    ("sendVenue", "ref:Message"),
    ("sendContact", "ref:Message"),
    ("sendPoll", "ref:Message"),
    ("sendChecklist", "ref:Message"),
    ("sendDice", "ref:Message"),
    ("sendMessageDraft", "bool[const=true default=-]"),
    ("sendChatAction", "bool[const=true default=-]"),
    ("setMessageReaction", "bool[const=true default=-]"),
    ("getUserProfilePhotos", "ref:UserProfilePhotos"),
    ("getUserProfileAudios", "ref:UserProfileAudios"),
    ("setUserEmojiStatus", "bool[const=true default=-]"),
    ("getFile", "ref:File"),
    ("banChatMember", "bool[const=true default=-]"),
    ("unbanChatMember", "bool[const=true default=-]"),
    ("restrictChatMember", "bool[const=true default=-]"),
    ("promoteChatMember", "bool[const=true default=-]"),
    (
        "setChatAdministratorCustomTitle",
        "bool[const=true default=-]",
    ),
    ("setChatMemberTag", "bool[const=true default=-]"),
    ("banChatSenderChat", "bool[const=true default=-]"),
    ("unbanChatSenderChat", "bool[const=true default=-]"),
    ("setChatPermissions", "bool[const=true default=-]"),
    ("exportChatInviteLink", "str"),
    ("createChatInviteLink", "ref:ChatInviteLink"),
    ("editChatInviteLink", "ref:ChatInviteLink"),
    ("createChatSubscriptionInviteLink", "ref:ChatInviteLink"),
    ("editChatSubscriptionInviteLink", "ref:ChatInviteLink"),
    ("revokeChatInviteLink", "ref:ChatInviteLink"),
    ("approveChatJoinRequest", "bool[const=true default=-]"),
    ("declineChatJoinRequest", "bool[const=true default=-]"),
    ("answerChatJoinRequestQuery", "bool[const=true default=-]"),
    ("sendChatJoinRequestWebApp", "bool[const=true default=-]"),
    ("setChatPhoto", "bool[const=true default=-]"),
    ("deleteChatPhoto", "bool[const=true default=-]"),
    ("setChatTitle", "bool[const=true default=-]"),
    ("setChatDescription", "bool[const=true default=-]"),
    ("pinChatMessage", "bool[const=true default=-]"),
    ("unpinChatMessage", "bool[const=true default=-]"),
    ("unpinAllChatMessages", "bool[const=true default=-]"),
    ("leaveChat", "bool[const=true default=-]"),
    ("getChat", "ref:ChatFullInfo"),
    ("getChatAdministrators", "array<ref:ChatMember>"),
    ("getChatMemberCount", "int"),
    ("getChatMember", "ref:ChatMember"),
    ("getChatShareThemeBackdrops", "ref:ChatShareThemeBackdrops"),
    ("getUserPersonalChatMessages", "array<ref:Message>"),
    ("setChatStickerSet", "bool[const=true default=-]"),
    ("deleteChatStickerSet", "bool[const=true default=-]"),
    ("getForumTopicIconStickers", "array<ref:Sticker>"),
    ("createForumTopic", "ref:ForumTopic"),
    ("editForumTopic", "bool[const=true default=-]"),
    ("closeForumTopic", "bool[const=true default=-]"),
    ("reopenForumTopic", "bool[const=true default=-]"),
    ("deleteForumTopic", "bool[const=true default=-]"),
    ("unpinAllForumTopicMessages", "bool[const=true default=-]"),
    ("editGeneralForumTopic", "bool[const=true default=-]"),
    ("closeGeneralForumTopic", "bool[const=true default=-]"),
    ("reopenGeneralForumTopic", "bool[const=true default=-]"),
    ("hideGeneralForumTopic", "bool[const=true default=-]"),
    ("unhideGeneralForumTopic", "bool[const=true default=-]"),
    (
        "unpinAllGeneralForumTopicMessages",
        "bool[const=true default=-]",
    ),
    ("answerCallbackQuery", "bool[const=true default=-]"),
    ("answerWidgetQuery", "bool[const=true default=-]"),
    ("answerGuestQuery", "ref:SentGuestMessage"),
    ("getUserChatBoosts", "ref:UserChatBoosts"),
    ("getBusinessConnection", "ref:BusinessConnection"),
    ("getManagedBotToken", "str"),
    ("replaceManagedBotToken", "str"),
    ("getManagedBotAccessSettings", "ref:BotAccessSettings"),
    ("setManagedBotAccessSettings", "bool[const=true default=-]"),
    ("setMySettings", "bool[const=true default=-]"),
    ("setMyCommands", "bool[const=true default=-]"),
    ("deleteMyCommands", "bool[const=true default=-]"),
    ("getMyCommands", "array<ref:BotCommand>"),
    ("setMyName", "bool[const=true default=-]"),
    ("getMyName", "ref:BotName"),
    ("setMyDescription", "bool[const=true default=-]"),
    ("getMyDescription", "ref:BotDescription"),
    ("setMyShortDescription", "bool[const=true default=-]"),
    ("getMyShortDescription", "ref:BotShortDescription"),
    ("setMyProfilePhoto", "bool[const=true default=-]"),
    ("removeMyProfilePhoto", "bool[const=true default=-]"),
    ("setChatMenuButton", "bool[const=true default=-]"),
    ("getChatMenuButton", "ref:MenuButton"),
    (
        "setMyDefaultAdministratorRights",
        "bool[const=true default=-]",
    ),
    (
        "getMyDefaultAdministratorRights",
        "ref:ChatAdministratorRights",
    ),
    ("getAvailableGifts", "ref:Gifts"),
    ("sendGift", "bool[const=true default=-]"),
    ("giftPremiumSubscription", "bool[const=true default=-]"),
    ("verifyUser", "bool[const=true default=-]"),
    ("verifyChat", "bool[const=true default=-]"),
    ("removeUserVerification", "bool[const=true default=-]"),
    ("removeChatVerification", "bool[const=true default=-]"),
    ("readBusinessMessage", "bool[const=true default=-]"),
    ("deleteBusinessMessages", "bool[const=true default=-]"),
    ("setBusinessAccountName", "bool[const=true default=-]"),
    ("setBusinessAccountUsername", "bool[const=true default=-]"),
    ("setBusinessAccountBio", "bool[const=true default=-]"),
    (
        "setBusinessAccountProfilePhoto",
        "bool[const=true default=-]",
    ),
    (
        "removeBusinessAccountProfilePhoto",
        "bool[const=true default=-]",
    ),
    (
        "setBusinessAccountGiftSettings",
        "bool[const=true default=-]",
    ),
    ("getBusinessAccountStarBalance", "ref:StarAmount"),
    ("transferBusinessAccountStars", "bool[const=true default=-]"),
    ("getBusinessAccountGifts", "ref:OwnedGifts"),
    ("getUserGifts", "ref:OwnedGifts"),
    ("getChatGifts", "ref:OwnedGifts"),
    ("getUniqueGift", "ref:UniqueGift"),
    ("convertGiftToStars", "bool[const=true default=-]"),
    ("upgradeGift", "bool[const=true default=-]"),
    ("transferGift", "bool[const=true default=-]"),
    ("deleteBusinessAccountGift", "bool[const=true default=-]"),
    ("postStory", "ref:Story"),
    ("repostStory", "ref:Story"),
    ("editStory", "ref:Story"),
    ("deleteStory", "bool[const=true default=-]"),
    ("answerWebAppQuery", "ref:SentWebAppMessage"),
    ("savePreparedInlineMessage", "ref:PreparedInlineMessage"),
    ("savePreparedKeyboardButton", "ref:PreparedKeyboardButton"),
    (
        "editMessageText",
        "or[ref:Message,bool[const=true default=-]]",
    ),
    (
        "editMessageCaption",
        "or[ref:Message,bool[const=true default=-]]",
    ),
    (
        "editMessageMedia",
        "or[ref:Message,bool[const=true default=-]]",
    ),
    (
        "editMessageLiveLocation",
        "or[ref:Message,bool[const=true default=-]]",
    ),
    (
        "stopMessageLiveLocation",
        "or[ref:Message,bool[const=true default=-]]",
    ),
    ("editMessageChecklist", "ref:Message"),
    ("editMessageWidgetData", "bool[const=true default=-]"),
    ("editSharedWidgetData", "bool[const=true default=-]"),
    (
        "editMessageReplyMarkup",
        "or[ref:Message,bool[const=true default=-]]",
    ),
    ("stopPoll", "ref:Poll"),
    ("editEphemeralMessageText", "bool[const=true default=-]"),
    ("editEphemeralMessageMedia", "bool[const=true default=-]"),
    ("editEphemeralMessageCaption", "bool[const=true default=-]"),
    (
        "editEphemeralMessageReplyMarkup",
        "bool[const=true default=-]",
    ),
    ("approveSuggestedPost", "bool[const=true default=-]"),
    ("declineSuggestedPost", "bool[const=true default=-]"),
    ("deleteMessage", "bool[const=true default=-]"),
    ("deleteMessages", "bool[const=true default=-]"),
    ("deleteEphemeralMessage", "bool[const=true default=-]"),
    ("deleteMessageReaction", "bool[const=true default=-]"),
    ("deleteAllMessageReactions", "bool[const=true default=-]"),
    ("sendSticker", "ref:Message"),
    ("getStickerSet", "ref:StickerSet"),
    ("getCustomEmojiStickers", "array<ref:Sticker>"),
    ("uploadStickerFile", "ref:File"),
    ("createNewStickerSet", "bool[const=true default=-]"),
    ("addStickerToSet", "bool[const=true default=-]"),
    ("setStickerPositionInSet", "bool[const=true default=-]"),
    ("deleteStickerFromSet", "bool[const=true default=-]"),
    ("replaceStickerInSet", "bool[const=true default=-]"),
    ("setStickerEmojiList", "bool[const=true default=-]"),
    ("setStickerKeywords", "bool[const=true default=-]"),
    ("setStickerMaskPosition", "bool[const=true default=-]"),
    ("setStickerSetTitle", "bool[const=true default=-]"),
    ("setStickerSetThumbnail", "bool[const=true default=-]"),
    (
        "setCustomEmojiStickerSetThumbnail",
        "bool[const=true default=-]",
    ),
    ("deleteStickerSet", "bool[const=true default=-]"),
    ("sendRichMessage", "ref:Message"),
    ("sendRichMessageDraft", "bool[const=true default=-]"),
    ("answerInlineQuery", "bool[const=true default=-]"),
    ("sendInvoice", "ref:Message"),
    ("createInvoiceLink", "str"),
    ("answerShippingQuery", "bool[const=true default=-]"),
    ("answerPreCheckoutQuery", "bool[const=true default=-]"),
    ("getMyStarBalance", "ref:StarAmount"),
    ("getStarTransactions", "ref:StarTransactions"),
    ("refundStarPayment", "bool[const=true default=-]"),
    ("editUserStarSubscription", "bool[const=true default=-]"),
    ("setPassportDataErrors", "bool[const=true default=-]"),
    ("sendGame", "ref:Message"),
    ("setGameScore", "or[ref:Message,bool[const=true default=-]]"),
    ("getGameHighScores", "array<ref:GameHighScore>"),
];

/// Pinned facet signatures (see `facet_signature`) for object
/// fields carrying nontrivial facets in the resolved pinned
/// contract. Enforced by `pin_field_kinds`/`check_object_facets`:
/// a facet addition, deletion, or change on any pinned field
/// fails even when the rendered Rust type text is unchanged.
pub const OBJECT_FACET_PINS: &[(&str, &str, &str)] = &[
    (
        "InaccessibleMessage",
        "date",
        "int[min=- max=- default=- literals=0]",
    ),
    ("BotFullInfo", "is_bot", "bool[const=true default=-]"),
    ("User", "is_premium", "bool[const=true default=-]"),
    (
        "User",
        "added_to_attachment_menu",
        "bool[const=true default=-]",
    ),
    (
        "Chat",
        "type",
        "str[min_len=- max_len=- default=- one_of=s7:private|s5:group|s10:supergroup|s7:channel const=-]",
    ),
    ("Chat", "is_forum", "bool[const=true default=-]"),
    ("Chat", "is_direct_messages", "bool[const=true default=-]"),
    (
        "ChatFullInfo",
        "type",
        "str[min_len=- max_len=- default=- one_of=s7:private|s5:group|s10:supergroup|s7:channel const=-]",
    ),
    ("ChatFullInfo", "is_forum", "bool[const=true default=-]"),
    (
        "ChatFullInfo",
        "is_direct_messages",
        "bool[const=true default=-]",
    ),
    (
        "ChatFullInfo",
        "has_private_forwards",
        "bool[const=true default=-]",
    ),
    (
        "ChatFullInfo",
        "has_restricted_voice_and_video_messages",
        "bool[const=true default=-]",
    ),
    (
        "ChatFullInfo",
        "join_to_send_messages",
        "bool[const=true default=-]",
    ),
    (
        "ChatFullInfo",
        "join_by_request",
        "bool[const=true default=-]",
    ),
    (
        "ChatFullInfo",
        "can_send_paid_media",
        "bool[const=true default=-]",
    ),
    (
        "ChatFullInfo",
        "has_aggressive_anti_spam_enabled",
        "bool[const=true default=-]",
    ),
    (
        "ChatFullInfo",
        "has_hidden_members",
        "bool[const=true default=-]",
    ),
    (
        "ChatFullInfo",
        "has_protected_content",
        "bool[const=true default=-]",
    ),
    (
        "ChatFullInfo",
        "has_visible_history",
        "bool[const=true default=-]",
    ),
    (
        "ChatFullInfo",
        "can_set_sticker_set",
        "bool[const=true default=-]",
    ),
    ("Message", "is_topic_message", "bool[const=true default=-]"),
    (
        "Message",
        "is_automatic_forward",
        "bool[const=true default=-]",
    ),
    (
        "Message",
        "has_protected_content",
        "bool[const=true default=-]",
    ),
    ("Message", "is_from_offline", "bool[const=true default=-]"),
    ("Message", "is_paid_post", "bool[const=true default=-]"),
    (
        "Message",
        "show_caption_above_media",
        "bool[const=true default=-]",
    ),
    ("Message", "has_media_spoiler", "bool[const=true default=-]"),
    ("Message", "delete_chat_photo", "bool[const=true default=-]"),
    (
        "Message",
        "group_chat_created",
        "bool[const=true default=-]",
    ),
    (
        "Message",
        "supergroup_chat_created",
        "bool[const=true default=-]",
    ),
    (
        "Message",
        "channel_chat_created",
        "bool[const=true default=-]",
    ),
    (
        "MessageEntity",
        "type",
        "str[min_len=- max_len=- default=- one_of=s7:mention|s7:hashtag|s7:cashtag|s11:bot_command|s3:url|s5:email|s12:phone_number|s16:bank_card_number|s11:ton_address|s4:bold|s6:italic|s9:underline|s13:strikethrough|s7:spoiler|s10:blockquote|s21:expandable_blockquote|s4:code|s3:pre|s9:text_link|s12:text_mention|s12:custom_emoji|s9:date_time const=-]",
    ),
    ("TextQuote", "is_manual", "bool[const=true default=-]"),
    (
        "ExternalReplyInfo",
        "has_media_spoiler",
        "bool[const=true default=-]",
    ),
    (
        "ReplyParameters",
        "quote",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "MessageOriginUser",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:user]",
    ),
    (
        "MessageOriginHiddenUser",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s11:hidden_user]",
    ),
    (
        "MessageOriginChat",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:chat]",
    ),
    (
        "MessageOriginChannel",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:channel]",
    ),
    (
        "VideoQuality",
        "codec",
        "str[min_len=- max_len=- default=- one_of=s4:h265|s4:av01 const=-]",
    ),
    (
        "PaidMediaLivePhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s10:live_photo]",
    ),
    (
        "PaidMediaPhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:photo]",
    ),
    (
        "PaidMediaPreview",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:preview]",
    ),
    (
        "PaidMediaVideo",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:video]",
    ),
    (
        "PollOption",
        "text",
        "str[min_len=1 max_len=100 default=- one_of=- const=-]",
    ),
    (
        "InputPollOption",
        "text",
        "str[min_len=1 max_len=100 default=- one_of=- const=-]",
    ),
    (
        "Poll",
        "question",
        "str[min_len=1 max_len=300 default=- one_of=- const=-]",
    ),
    (
        "Poll",
        "type",
        "str[min_len=- max_len=- default=- one_of=s7:regular|s4:quiz const=-]",
    ),
    (
        "Poll",
        "explanation",
        "str[min_len=0 max_len=200 default=- one_of=- const=-]",
    ),
    (
        "Checklist",
        "others_can_add_tasks",
        "bool[const=true default=-]",
    ),
    (
        "Checklist",
        "others_can_mark_tasks_as_done",
        "bool[const=true default=-]",
    ),
    (
        "InputChecklistTask",
        "text",
        "str[min_len=1 max_len=100 default=- one_of=- const=-]",
    ),
    (
        "InputChecklist",
        "title",
        "str[min_len=1 max_len=255 default=- one_of=- const=-]",
    ),
    (
        "BotSubscriptionUpdated",
        "state",
        "str[min_len=- max_len=- default=- one_of=s8:canceled|s6:active|s6:failed const=-]",
    ),
    (
        "BackgroundFillSolid",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:solid]",
    ),
    (
        "BackgroundFillGradient",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:gradient]",
    ),
    (
        "BackgroundFillFreeformGradient",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s17:freeform_gradient]",
    ),
    (
        "BackgroundTypeFill",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:fill]",
    ),
    (
        "BackgroundTypeWallpaper",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:wallpaper]",
    ),
    (
        "BackgroundTypeWallpaper",
        "is_blurred",
        "bool[const=true default=-]",
    ),
    (
        "BackgroundTypeWallpaper",
        "is_moving",
        "bool[const=true default=-]",
    ),
    (
        "BackgroundTypePattern",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:pattern]",
    ),
    (
        "BackgroundTypePattern",
        "is_inverted",
        "bool[const=true default=-]",
    ),
    (
        "BackgroundTypePattern",
        "is_moving",
        "bool[const=true default=-]",
    ),
    (
        "BackgroundTypeChatTheme",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s10:chat_theme]",
    ),
    (
        "ForumTopicCreated",
        "is_name_implicit",
        "bool[const=true default=-]",
    ),
    (
        "DirectMessagePriceChanged",
        "direct_message_star_count",
        "int[min=- max=- default=0 literals=-]",
    ),
    (
        "SuggestedPostPaid",
        "currency",
        "str[min_len=- max_len=- default=- one_of=s3:XTR|s3:TON const=-]",
    ),
    (
        "SuggestedPostRefunded",
        "reason",
        "str[min_len=- max_len=- default=- one_of=s12:post_deleted|s16:payment_refunded const=-]",
    ),
    ("Giveaway", "only_new_members", "bool[const=true default=-]"),
    (
        "Giveaway",
        "has_public_winners",
        "bool[const=true default=-]",
    ),
    (
        "GiveawayWinners",
        "only_new_members",
        "bool[const=true default=-]",
    ),
    (
        "GiveawayWinners",
        "was_refunded",
        "bool[const=true default=-]",
    ),
    (
        "GiveawayCompleted",
        "is_star_giveaway",
        "bool[const=true default=-]",
    ),
    (
        "SuggestedPostPrice",
        "currency",
        "str[min_len=- max_len=- default=- one_of=s3:XTR|s3:TON const=-]",
    ),
    (
        "SuggestedPostInfo",
        "state",
        "str[min_len=- max_len=- default=- one_of=s7:pending|s8:approved|s8:declined const=-]",
    ),
    (
        "ReplyKeyboardMarkup",
        "is_persistent",
        "bool[const=- default=false]",
    ),
    (
        "ReplyKeyboardMarkup",
        "resize_keyboard",
        "bool[const=- default=false]",
    ),
    (
        "ReplyKeyboardMarkup",
        "one_time_keyboard",
        "bool[const=- default=false]",
    ),
    (
        "ReplyKeyboardMarkup",
        "input_field_placeholder",
        "str[min_len=1 max_len=64 default=- one_of=- const=-]",
    ),
    (
        "KeyboardButton",
        "style",
        "str[min_len=- max_len=- default=- one_of=s6:danger|s7:success|s7:primary const=-]",
    ),
    (
        "KeyboardButtonRequestUsers",
        "max_quantity",
        "int[min=- max=- default=1 literals=-]",
    ),
    (
        "KeyboardButtonRequestManagedBot",
        "suggested_username",
        "str[min_len=- max_len=- default=- one_of=s4:game|s3:gay|s3:bot const=-]",
    ),
    (
        "ReplyKeyboardRemove",
        "remove_keyboard",
        "bool[const=true default=-]",
    ),
    (
        "InlineKeyboardButton",
        "style",
        "str[min_len=- max_len=- default=- one_of=s6:danger|s7:success|s7:primary const=-]",
    ),
    (
        "CopyTextButton",
        "text",
        "str[min_len=1 max_len=256 default=- one_of=- const=-]",
    ),
    (
        "WidgetQueryTypeData",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:data]",
    ),
    (
        "WidgetQueryTypeSignData",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:sign_data]",
    ),
    (
        "WidgetQueryTypeSentTransaction",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s16:sent_transaction]",
    ),
    (
        "WidgetQuery",
        "chat_type",
        "str[min_len=- max_len=- default=- one_of=s6:sender|s7:private|s5:group|s10:supergroup|s7:channel const=-]",
    ),
    ("ForceReply", "force_reply", "bool[const=true default=-]"),
    (
        "ForceReply",
        "input_field_placeholder",
        "str[min_len=1 max_len=64 default=- one_of=- const=-]",
    ),
    (
        "ChatMemberOwner",
        "status",
        "str[min_len=- max_len=- default=- one_of=- const=s7:creator]",
    ),
    (
        "ChatMemberAdministrator",
        "status",
        "str[min_len=- max_len=- default=- one_of=- const=s13:administrator]",
    ),
    (
        "ChatMemberMember",
        "status",
        "str[min_len=- max_len=- default=- one_of=- const=s6:member]",
    ),
    (
        "ChatMemberRestricted",
        "status",
        "str[min_len=- max_len=- default=- one_of=- const=s10:restricted]",
    ),
    (
        "ChatMemberLeft",
        "status",
        "str[min_len=- max_len=- default=- one_of=- const=s4:left]",
    ),
    (
        "ChatMemberBanned",
        "status",
        "str[min_len=- max_len=- default=- one_of=- const=s6:kicked]",
    ),
    (
        "EmojiTypeEmoji",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:emoji]",
    ),
    (
        "EmojiTypeCustomEmoji",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s12:custom_emoji]",
    ),
    (
        "ChatShareThemeEmoji",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:emoji]",
    ),
    (
        "ChatShareThemeUniqueGift",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s11:unique_gift]",
    ),
    (
        "StoryAreaTypeLocation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:location]",
    ),
    (
        "StoryAreaTypeSuggestedReaction",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s18:suggested_reaction]",
    ),
    (
        "StoryAreaTypeLink",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:link]",
    ),
    (
        "StoryAreaTypeWeather",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:weather]",
    ),
    (
        "StoryAreaTypeUniqueGift",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s11:unique_gift]",
    ),
    (
        "ChatLocation",
        "address",
        "str[min_len=1 max_len=64 default=- one_of=- const=-]",
    ),
    (
        "ReactionTypeEmoji",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:emoji]",
    ),
    (
        "ReactionTypeEmoji",
        "emoji",
        "str[min_len=- max_len=- default=- one_of=s3:❤|s4:👍|s4:👎|s4:🔥|s4:🥰|s4:👏|s4:😁|s4:🤔|s4:🤯|s4:😱|s4:🤬|s4:😢|s4:🎉|s4:🤩|s4:🤮|s4:💩|s4:🙏|s4:👌|s4:🕊|s4:🤡|s4:🥱|s4:🥴|s4:😍|s4:🐳|s10:❤‍🔥|s4:🌚|s4:🌭|s4:💯|s4:🤣|s3:⚡|s4:🍌|s4:🏆|s4:💔|s4:🤨|s4:😐|s4:🍓|s4:🍾|s4:💋|s4:🖕|s4:😈|s4:😴|s4:😭|s4:🤓|s4:👻|s11:👨‍💻|s4:👀|s4:🎃|s4:🙈|s4:😇|s4:😨|s4:🤝|s3:✍|s4:🤗|s4:🫡|s4:🎅|s4:🎄|s3:☃|s4:💅|s4:🤪|s4:🗿|s4:🆒|s4:💘|s4:🙉|s4:🦄|s4:😘|s4:💊|s4:🙊|s4:😎|s4:👾|s10:🤷‍♂|s4:🤷|s10:🤷‍♀|s4:😡 const=-]",
    ),
    (
        "ReactionTypeCustomEmoji",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s12:custom_emoji]",
    ),
    (
        "ReactionTypePaid",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:paid]",
    ),
    (
        "ForumTopic",
        "is_name_implicit",
        "bool[const=true default=-]",
    ),
    ("Gift", "is_premium", "bool[const=true default=-]"),
    ("Gift", "has_colors", "bool[const=true default=-]"),
    (
        "UniqueGiftModel",
        "rarity",
        "str[min_len=- max_len=- default=- one_of=s8:uncommon|s4:rare|s4:epic|s9:legendary const=-]",
    ),
    ("UniqueGift", "is_premium", "bool[const=true default=-]"),
    ("UniqueGift", "is_burned", "bool[const=true default=-]"),
    (
        "UniqueGift",
        "is_from_blockchain",
        "bool[const=true default=-]",
    ),
    (
        "GiftInfo",
        "is_upgrade_separate",
        "bool[const=true default=-]",
    ),
    ("GiftInfo", "can_be_upgraded", "bool[const=true default=-]"),
    ("GiftInfo", "is_private", "bool[const=true default=-]"),
    (
        "UniqueGiftInfo",
        "origin",
        "str[min_len=- max_len=- default=- one_of=s7:upgrade|s8:transfer|s6:resale|s14:gifted_upgrade|s5:offer const=-]",
    ),
    ("UniqueGiftInfo", "is_private", "bool[const=true default=-]"),
    (
        "UniqueGiftInfo",
        "last_resale_currency",
        "str[min_len=- max_len=- default=- one_of=s3:XTR|s3:TON const=-]",
    ),
    (
        "OwnedGiftRegular",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:regular]",
    ),
    (
        "OwnedGiftRegular",
        "is_private",
        "bool[const=true default=-]",
    ),
    ("OwnedGiftRegular", "is_saved", "bool[const=true default=-]"),
    (
        "OwnedGiftRegular",
        "can_be_upgraded",
        "bool[const=true default=-]",
    ),
    (
        "OwnedGiftRegular",
        "was_refunded",
        "bool[const=true default=-]",
    ),
    (
        "OwnedGiftRegular",
        "is_upgrade_separate",
        "bool[const=true default=-]",
    ),
    (
        "OwnedGiftUnique",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:unique]",
    ),
    ("OwnedGiftUnique", "is_saved", "bool[const=true default=-]"),
    (
        "OwnedGiftUnique",
        "can_be_transferred",
        "bool[const=true default=-]",
    ),
    (
        "BotCommand",
        "command",
        "str[min_len=1 max_len=32 default=- one_of=- const=-]",
    ),
    (
        "BotCommand",
        "description",
        "str[min_len=1 max_len=256 default=- one_of=- const=-]",
    ),
    (
        "BotCommandScopeDefault",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:default]",
    ),
    (
        "BotCommandScopeAllPrivateChats",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s17:all_private_chats]",
    ),
    (
        "BotCommandScopeAllGroupChats",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s15:all_group_chats]",
    ),
    (
        "BotCommandScopeAllChatAdministrators",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s23:all_chat_administrators]",
    ),
    (
        "BotCommandScopeChat",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:chat]",
    ),
    (
        "BotCommandScopeChatAdministrators",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s19:chat_administrators]",
    ),
    (
        "BotCommandScopeChatMember",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s11:chat_member]",
    ),
    (
        "MenuButtonCommands",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:commands]",
    ),
    (
        "MenuButtonWebApp",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:web_app]",
    ),
    (
        "MenuButtonDefault",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:default]",
    ),
    (
        "ChatBoostSourcePremium",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s7:premium]",
    ),
    (
        "ChatBoostSourceGiftCode",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s9:gift_code]",
    ),
    (
        "ChatBoostSourceGiveaway",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s8:giveaway]",
    ),
    (
        "ChatBoostSourceGiveaway",
        "is_unclaimed",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_reply",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_read_messages",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_delete_sent_messages",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_delete_all_messages",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_edit_name",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_edit_bio",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_edit_profile_photo",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_edit_username",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_change_gift_settings",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_view_gifts_and_stars",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_convert_gifts_to_stars",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_transfer_and_upgrade_gifts",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_transfer_stars",
        "bool[const=true default=-]",
    ),
    (
        "BusinessBotRights",
        "can_manage_stories",
        "bool[const=true default=-]",
    ),
    (
        "InputMediaAnimation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:animation]",
    ),
    (
        "InputMediaAnimation",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InputMediaAudio",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:audio]",
    ),
    (
        "InputMediaAudio",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InputMediaDocument",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:document]",
    ),
    (
        "InputMediaDocument",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InputMediaLink",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:link]",
    ),
    (
        "InputMediaLivePhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s10:live_photo]",
    ),
    (
        "InputMediaLivePhoto",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InputMediaLocation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:location]",
    ),
    (
        "InputMediaPhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:photo]",
    ),
    (
        "InputMediaPhoto",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InputMediaSticker",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:sticker]",
    ),
    (
        "InputMediaVenue",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:venue]",
    ),
    (
        "InputMediaVideo",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:video]",
    ),
    (
        "InputMediaVideo",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InputMediaVoiceNote",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s10:voice_note]",
    ),
    (
        "InputMediaVoiceNote",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InputPaidMediaLivePhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s10:live_photo]",
    ),
    (
        "InputPaidMediaPhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:photo]",
    ),
    (
        "InputPaidMediaVideo",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:video]",
    ),
    (
        "InputProfilePhotoStatic",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:static]",
    ),
    (
        "InputProfilePhotoAnimated",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:animated]",
    ),
    (
        "InputStoryContentPhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:photo]",
    ),
    (
        "InputStoryContentVideo",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:video]",
    ),
    (
        "Sticker",
        "type",
        "str[min_len=- max_len=- default=- one_of=s7:regular|s4:mask|s12:custom_emoji const=-]",
    ),
    ("Sticker", "needs_repainting", "bool[const=true default=-]"),
    (
        "StickerSet",
        "sticker_type",
        "str[min_len=- max_len=- default=- one_of=s7:regular|s4:mask|s12:custom_emoji const=-]",
    ),
    (
        "MaskPosition",
        "point",
        "str[min_len=- max_len=- default=- one_of=s8:forehead|s4:eyes|s5:mouth|s4:chin const=-]",
    ),
    (
        "InputSticker",
        "format",
        "str[min_len=- max_len=- default=- one_of=s6:static|s8:animated|s5:video const=-]",
    ),
    (
        "InputRichMessageMedia",
        "id",
        "str[min_len=1 max_len=64 default=- one_of=- const=-]",
    ),
    (
        "RichMessageButton",
        "style",
        "str[min_len=- max_len=- default=- one_of=s6:danger|s7:success|s7:primary|s4:link const=-]",
    ),
    (
        "RichTextBold",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:bold]",
    ),
    (
        "RichTextItalic",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:italic]",
    ),
    (
        "RichTextUnderline",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:underline]",
    ),
    (
        "RichTextStrikethrough",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s13:strikethrough]",
    ),
    (
        "RichTextSpoiler",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:spoiler]",
    ),
    (
        "RichTextDateTime",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:date_time]",
    ),
    (
        "RichTextTextMention",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s12:text_mention]",
    ),
    (
        "RichTextSubscript",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:subscript]",
    ),
    (
        "RichTextSuperscript",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s11:superscript]",
    ),
    (
        "RichTextMarked",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:marked]",
    ),
    (
        "RichTextCode",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:code]",
    ),
    (
        "RichTextCustomEmoji",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s12:custom_emoji]",
    ),
    (
        "RichTextMathematicalExpression",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s23:mathematical_expression]",
    ),
    (
        "RichTextUrl",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s3:url]",
    ),
    (
        "RichTextEmailAddress",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s13:email_address]",
    ),
    (
        "RichTextPhoneNumber",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s12:phone_number]",
    ),
    (
        "RichTextBankCardNumber",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s16:bank_card_number]",
    ),
    (
        "RichTextTonAddress",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s11:ton_address]",
    ),
    (
        "RichTextMention",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:mention]",
    ),
    (
        "RichTextHashtag",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:hashtag]",
    ),
    (
        "RichTextCashtag",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:cashtag]",
    ),
    (
        "RichTextBotCommand",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s11:bot_command]",
    ),
    (
        "RichTextButton",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:button]",
    ),
    (
        "RichTextAnchor",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:anchor]",
    ),
    (
        "RichTextAnchorLink",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s11:anchor_link]",
    ),
    (
        "RichTextReference",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:reference]",
    ),
    (
        "RichTextReferenceLink",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s14:reference_link]",
    ),
    (
        "RichBlockTableCell",
        "is_header",
        "bool[const=true default=-]",
    ),
    (
        "RichBlockTableCell",
        "align",
        "str[min_len=- max_len=- default=- one_of=s4:left|s6:center|s5:right const=-]",
    ),
    (
        "RichBlockTableCell",
        "valign",
        "str[min_len=- max_len=- default=- one_of=s3:top|s6:middle|s6:bottom const=-]",
    ),
    (
        "RichBlockListItem",
        "has_checkbox",
        "bool[const=true default=-]",
    ),
    (
        "RichBlockListItem",
        "is_checked",
        "bool[const=true default=-]",
    ),
    (
        "RichBlockListItem",
        "type",
        "str[min_len=- max_len=- default=- one_of=s1:a|s1:A|s1:i|s1:I|s1:1 const=-]",
    ),
    (
        "RichBlockParagraph",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:paragraph]",
    ),
    (
        "RichBlockSectionHeading",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:heading]",
    ),
    (
        "RichBlockPreformatted",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s3:pre]",
    ),
    (
        "RichBlockFooter",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:footer]",
    ),
    (
        "RichBlockDivider",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:divider]",
    ),
    (
        "RichBlockMathematicalExpression",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s23:mathematical_expression]",
    ),
    (
        "RichBlockAnchor",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:anchor]",
    ),
    (
        "RichBlockList",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:list]",
    ),
    (
        "RichBlockBlockQuotation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s10:blockquote]",
    ),
    (
        "RichBlockExpandableBlockQuotation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s21:expandable_blockquote]",
    ),
    (
        "RichBlockPullQuotation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:pullquote]",
    ),
    (
        "RichBlockCollage",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:collage]",
    ),
    (
        "RichBlockSlideshow",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:slideshow]",
    ),
    (
        "RichBlockTable",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:table]",
    ),
    (
        "RichBlockTable",
        "is_bordered",
        "bool[const=true default=-]",
    ),
    ("RichBlockTable", "is_striped", "bool[const=true default=-]"),
    ("RichBlockTable", "is_compact", "bool[const=true default=-]"),
    (
        "RichBlockDetails",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:details]",
    ),
    ("RichBlockDetails", "is_open", "bool[const=true default=-]"),
    (
        "RichBlockMap",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s3:map]",
    ),
    (
        "RichBlockButtons",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:buttons]",
    ),
    (
        "RichBlockButtons",
        "align",
        "str[min_len=- max_len=- default=- one_of=s4:left|s6:center|s5:right const=-]",
    ),
    (
        "RichBlockAnimation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:animation]",
    ),
    (
        "RichBlockAnimation",
        "has_spoiler",
        "bool[const=true default=-]",
    ),
    (
        "RichBlockAudio",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:audio]",
    ),
    (
        "RichBlockDocument",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:document]",
    ),
    (
        "RichBlockPhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:photo]",
    ),
    (
        "RichBlockPhoto",
        "has_spoiler",
        "bool[const=true default=-]",
    ),
    (
        "RichBlockVideo",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:video]",
    ),
    (
        "RichBlockVideo",
        "has_spoiler",
        "bool[const=true default=-]",
    ),
    (
        "RichBlockVoiceNote",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s10:voice_note]",
    ),
    (
        "RichBlockThinking",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:thinking]",
    ),
    (
        "InputRichBlockListItem",
        "has_checkbox",
        "bool[const=true default=-]",
    ),
    (
        "InputRichBlockListItem",
        "is_checked",
        "bool[const=true default=-]",
    ),
    (
        "InputRichBlockListItem",
        "type",
        "str[min_len=- max_len=- default=- one_of=s1:a|s1:A|s1:i|s1:I|s1:1 const=-]",
    ),
    (
        "InputRichBlockParagraph",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:paragraph]",
    ),
    (
        "InputRichBlockSectionHeading",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:heading]",
    ),
    (
        "InputRichBlockPreformatted",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s3:pre]",
    ),
    (
        "InputRichBlockFooter",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:footer]",
    ),
    (
        "InputRichBlockDivider",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:divider]",
    ),
    (
        "InputRichBlockMathematicalExpression",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s23:mathematical_expression]",
    ),
    (
        "InputRichBlockAnchor",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:anchor]",
    ),
    (
        "InputRichBlockList",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:list]",
    ),
    (
        "InputRichBlockBlockQuotation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s10:blockquote]",
    ),
    (
        "InputRichBlockExpandableBlockQuotation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s21:expandable_blockquote]",
    ),
    (
        "InputRichBlockPullQuotation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:pullquote]",
    ),
    (
        "InputRichBlockCollage",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:collage]",
    ),
    (
        "InputRichBlockSlideshow",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:slideshow]",
    ),
    (
        "InputRichBlockTable",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:table]",
    ),
    (
        "InputRichBlockTable",
        "is_bordered",
        "bool[const=true default=-]",
    ),
    (
        "InputRichBlockTable",
        "is_striped",
        "bool[const=true default=-]",
    ),
    (
        "InputRichBlockTable",
        "is_compact",
        "bool[const=true default=-]",
    ),
    (
        "InputRichBlockDetails",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:details]",
    ),
    (
        "InputRichBlockDetails",
        "is_open",
        "bool[const=true default=-]",
    ),
    (
        "InputRichBlockMap",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s3:map]",
    ),
    (
        "InputRichBlockButtons",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:buttons]",
    ),
    (
        "InputRichBlockButtons",
        "align",
        "str[min_len=- max_len=- default=- one_of=s4:left|s6:center|s5:right const=-]",
    ),
    (
        "InputRichBlockAnimation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:animation]",
    ),
    (
        "InputRichBlockAudio",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:audio]",
    ),
    (
        "InputRichBlockDocument",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:document]",
    ),
    (
        "InputRichBlockPhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:photo]",
    ),
    (
        "InputRichBlockVideo",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:video]",
    ),
    (
        "InputRichBlockVoiceNote",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s10:voice_note]",
    ),
    (
        "InputRichBlockThinking",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:thinking]",
    ),
    (
        "InlineQuery",
        "chat_type",
        "str[min_len=- max_len=- default=- one_of=s6:sender|s7:private|s5:group|s10:supergroup|s7:channel const=-]",
    ),
    (
        "InlineQueryResultsButton",
        "start_parameter",
        "str[min_len=1 max_len=64 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultArticle",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:article]",
    ),
    (
        "InlineQueryResultPhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:photo]",
    ),
    (
        "InlineQueryResultPhoto",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultGif",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s3:gif]",
    ),
    (
        "InlineQueryResultGif",
        "thumbnail_mime_type",
        "str[min_len=- max_len=- default=s10:image/jpeg one_of=s10:image/jpeg|s9:image/gif|s9:video/mp4 const=-]",
    ),
    (
        "InlineQueryResultGif",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultMpeg4Gif",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:mpeg4_gif]",
    ),
    (
        "InlineQueryResultMpeg4Gif",
        "thumbnail_mime_type",
        "str[min_len=- max_len=- default=s10:image/jpeg one_of=s10:image/jpeg|s9:image/gif|s9:video/mp4 const=-]",
    ),
    (
        "InlineQueryResultMpeg4Gif",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultVideo",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:video]",
    ),
    (
        "InlineQueryResultVideo",
        "mime_type",
        "str[min_len=- max_len=- default=- one_of=s9:text/html|s9:video/mp4 const=-]",
    ),
    (
        "InlineQueryResultVideo",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultAudio",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:audio]",
    ),
    (
        "InlineQueryResultAudio",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultVoice",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:voice]",
    ),
    (
        "InlineQueryResultVoice",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultDocument",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:document]",
    ),
    (
        "InlineQueryResultDocument",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultDocument",
        "mime_type",
        "str[min_len=- max_len=- default=- one_of=s15:application/pdf|s15:application/zip const=-]",
    ),
    (
        "InlineQueryResultLocation",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:location]",
    ),
    (
        "InlineQueryResultVenue",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:venue]",
    ),
    (
        "InlineQueryResultContact",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:contact]",
    ),
    (
        "InlineQueryResultGame",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:game]",
    ),
    (
        "InlineQueryResultCachedPhoto",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:photo]",
    ),
    (
        "InlineQueryResultCachedPhoto",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultCachedGif",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s3:gif]",
    ),
    (
        "InlineQueryResultCachedGif",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultCachedMpeg4Gif",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:mpeg4_gif]",
    ),
    (
        "InlineQueryResultCachedMpeg4Gif",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultCachedSticker",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:sticker]",
    ),
    (
        "InlineQueryResultCachedDocument",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:document]",
    ),
    (
        "InlineQueryResultCachedDocument",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultCachedVideo",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:video]",
    ),
    (
        "InlineQueryResultCachedVideo",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultCachedVoice",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:voice]",
    ),
    (
        "InlineQueryResultCachedVoice",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InlineQueryResultCachedAudio",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:audio]",
    ),
    (
        "InlineQueryResultCachedAudio",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InputTextMessageContent",
        "message_text",
        "str[min_len=1 max_len=4096 default=- one_of=- const=-]",
    ),
    (
        "InputInvoiceMessageContent",
        "title",
        "str[min_len=1 max_len=32 default=- one_of=- const=-]",
    ),
    (
        "InputInvoiceMessageContent",
        "description",
        "str[min_len=1 max_len=255 default=- one_of=- const=-]",
    ),
    (
        "InputInvoiceMessageContent",
        "max_tip_amount",
        "int[min=- max=- default=0 literals=-]",
    ),
    (
        "InputWidgetMessageContent",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "InputSharedWidgetMessageContent",
        "caption",
        "str[min_len=0 max_len=1024 default=- one_of=- const=-]",
    ),
    (
        "SuccessfulPayment",
        "is_recurring",
        "bool[const=true default=-]",
    ),
    (
        "SuccessfulPayment",
        "is_first_recurring",
        "bool[const=true default=-]",
    ),
    (
        "RefundedPayment",
        "currency",
        "str[min_len=- max_len=- default=- one_of=- const=s3:XTR]",
    ),
    (
        "RevenueWithdrawalStatePending",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s7:pending]",
    ),
    (
        "RevenueWithdrawalStateSucceeded",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s9:succeeded]",
    ),
    (
        "RevenueWithdrawalStateFailed",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s6:failed]",
    ),
    (
        "TransactionPartnerUser",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:user]",
    ),
    (
        "TransactionPartnerUser",
        "transaction_type",
        "str[min_len=- max_len=- default=- one_of=s15:invoice_payment|s18:paid_media_payment|s13:gift_purchase|s16:premium_purchase|s25:business_account_transfer const=-]",
    ),
    (
        "TransactionPartnerChat",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s4:chat]",
    ),
    (
        "TransactionPartnerAffiliateProgram",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s17:affiliate_program]",
    ),
    (
        "TransactionPartnerFragment",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s8:fragment]",
    ),
    (
        "TransactionPartnerTelegramAds",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s12:telegram_ads]",
    ),
    (
        "TransactionPartnerTelegramApi",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s12:telegram_api]",
    ),
    (
        "TransactionPartnerOther",
        "type",
        "str[min_len=- max_len=- default=- one_of=- const=s5:other]",
    ),
    (
        "EncryptedPassportElement",
        "type",
        "str[min_len=- max_len=- default=- one_of=s16:personal_details|s8:passport|s14:driver_license|s13:identity_card|s17:internal_passport|s7:address|s12:utility_bill|s14:bank_statement|s16:rental_agreement|s21:passport_registration|s22:temporary_registration|s12:phone_number|s5:email const=-]",
    ),
    (
        "PassportElementErrorDataField",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s4:data]",
    ),
    (
        "PassportElementErrorDataField",
        "type",
        "str[min_len=- max_len=- default=- one_of=s16:personal_details|s8:passport|s14:driver_license|s13:identity_card|s17:internal_passport|s7:address const=-]",
    ),
    (
        "PassportElementErrorFrontSide",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s10:front_side]",
    ),
    (
        "PassportElementErrorFrontSide",
        "type",
        "str[min_len=- max_len=- default=- one_of=s8:passport|s14:driver_license|s13:identity_card|s17:internal_passport const=-]",
    ),
    (
        "PassportElementErrorReverseSide",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s12:reverse_side]",
    ),
    (
        "PassportElementErrorReverseSide",
        "type",
        "str[min_len=- max_len=- default=- one_of=s14:driver_license|s13:identity_card const=-]",
    ),
    (
        "PassportElementErrorSelfie",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s6:selfie]",
    ),
    (
        "PassportElementErrorSelfie",
        "type",
        "str[min_len=- max_len=- default=- one_of=s8:passport|s14:driver_license|s13:identity_card|s17:internal_passport const=-]",
    ),
    (
        "PassportElementErrorFile",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s4:file]",
    ),
    (
        "PassportElementErrorFile",
        "type",
        "str[min_len=- max_len=- default=- one_of=s12:utility_bill|s14:bank_statement|s16:rental_agreement|s21:passport_registration|s22:temporary_registration const=-]",
    ),
    (
        "PassportElementErrorFiles",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s5:files]",
    ),
    (
        "PassportElementErrorFiles",
        "type",
        "str[min_len=- max_len=- default=- one_of=s12:utility_bill|s14:bank_statement|s16:rental_agreement|s21:passport_registration|s22:temporary_registration const=-]",
    ),
    (
        "PassportElementErrorTranslationFile",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s16:translation_file]",
    ),
    (
        "PassportElementErrorTranslationFile",
        "type",
        "str[min_len=- max_len=- default=- one_of=s8:passport|s14:driver_license|s13:identity_card|s17:internal_passport|s12:utility_bill|s14:bank_statement|s16:rental_agreement|s21:passport_registration|s22:temporary_registration const=-]",
    ),
    (
        "PassportElementErrorTranslationFiles",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s17:translation_files]",
    ),
    (
        "PassportElementErrorTranslationFiles",
        "type",
        "str[min_len=- max_len=- default=- one_of=s8:passport|s14:driver_license|s13:identity_card|s17:internal_passport|s12:utility_bill|s14:bank_statement|s16:rental_agreement|s21:passport_registration|s22:temporary_registration const=-]",
    ),
    (
        "PassportElementErrorUnspecified",
        "source",
        "str[min_len=- max_len=- default=- one_of=- const=s11:unspecified]",
    ),
    (
        "Game",
        "text",
        "str[min_len=0 max_len=4096 default=- one_of=- const=-]",
    ),
];

/// Pinned `param_ty` override values (rendered `Type`), generated
/// from the pinned `schema_overrides.json`. Bidirectional
/// completeness vs that profile is asserted by the harness;
/// the generic relation checker in `build_schema` is the
/// semantic precondition against the live contract `Ty`.
pub const PARAM_TY_PINS: &[(&str, &str, &str)] = &[
    ("addStickerToSet", "user_id", "UserId"),
    ("answerCallbackQuery", "cache_time", "Option<u32>"),
    (
        "answerCallbackQuery",
        "callback_query_id",
        "CallbackQueryId",
    ),
    (
        "answerChatJoinRequestQuery",
        "result",
        "ChatJoinRequestQueryResult",
    ),
    ("answerInlineQuery", "cache_time", "Option<u32>"),
    ("answerInlineQuery", "inline_query_id", "InlineQueryId"),
    (
        "answerPreCheckoutQuery",
        "pre_checkout_query_id",
        "PreCheckoutQueryId",
    ),
    (
        "answerShippingQuery",
        "shipping_query_id",
        "ShippingQueryId",
    ),
    ("approveChatJoinRequest", "chat_id", "Recipient"),
    ("approveChatJoinRequest", "user_id", "UserId"),
    ("approveSuggestedPost", "chat_id", "ChatId"),
    ("approveSuggestedPost", "message_id", "MessageId"),
    ("approveSuggestedPost", "send_date", "Option<u64>"),
    ("banChatMember", "chat_id", "Recipient"),
    ("banChatMember", "until_date", "Option<u64>"),
    ("banChatMember", "user_id", "UserId"),
    ("banChatSenderChat", "chat_id", "Recipient"),
    ("banChatSenderChat", "sender_chat_id", "ChatId"),
    ("closeForumTopic", "chat_id", "Recipient"),
    ("closeForumTopic", "message_thread_id", "ThreadId"),
    ("closeGeneralForumTopic", "chat_id", "Recipient"),
    (
        "convertGiftToStars",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("convertGiftToStars", "owned_gift_id", "OwnedGiftId"),
    ("copyMessage", "chat_id", "Recipient"),
    ("copyMessage", "direct_messages_topic_id", "Option<TopicId>"),
    ("copyMessage", "from_chat_id", "Recipient"),
    ("copyMessage", "message_effect_id", "Option<EffectId>"),
    ("copyMessage", "message_id", "MessageId"),
    ("copyMessage", "message_thread_id", "Option<ThreadId>"),
    ("copyMessage", "parse_mode", "Option<ParseMode>"),
    ("copyMessage", "reply_markup", "Option<ReplyMarkup>"),
    ("copyMessage", "video_start_timestamp", "Option<Seconds>"),
    ("copyMessages", "chat_id", "Recipient"),
    (
        "copyMessages",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("copyMessages", "from_chat_id", "Recipient"),
    ("copyMessages", "message_ids", "Vec<MessageId>"),
    ("copyMessages", "message_thread_id", "Option<ThreadId>"),
    ("createChatInviteLink", "chat_id", "Recipient"),
    ("createChatInviteLink", "member_limit", "Option<u32>"),
    ("createChatSubscriptionInviteLink", "chat_id", "Recipient"),
    (
        "createChatSubscriptionInviteLink",
        "subscription_period",
        "Seconds",
    ),
    (
        "createChatSubscriptionInviteLink",
        "subscription_price",
        "u32",
    ),
    ("createForumTopic", "chat_id", "Recipient"),
    ("createForumTopic", "icon_color", "Option<Rgb>"),
    (
        "createForumTopic",
        "icon_custom_emoji_id",
        "Option<CustomEmojiId>",
    ),
    (
        "createInvoiceLink",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("createInvoiceLink", "max_tip_amount", "Option<u32>"),
    ("createInvoiceLink", "photo_height", "Option<u32>"),
    ("createInvoiceLink", "photo_size", "Option<u32>"),
    ("createInvoiceLink", "photo_width", "Option<u32>"),
    (
        "createInvoiceLink",
        "subscription_period",
        "Option<Seconds>",
    ),
    (
        "createInvoiceLink",
        "suggested_tip_amounts",
        "Option<Vec<u32>>",
    ),
    ("createNewStickerSet", "sticker_type", "Option<StickerType>"),
    ("createNewStickerSet", "user_id", "UserId"),
    ("declineChatJoinRequest", "chat_id", "Recipient"),
    ("declineChatJoinRequest", "user_id", "UserId"),
    ("declineSuggestedPost", "chat_id", "ChatId"),
    ("declineSuggestedPost", "message_id", "MessageId"),
    (
        "deleteAllMessageReactions",
        "actor_chat_id",
        "Option<ChatId>",
    ),
    ("deleteAllMessageReactions", "chat_id", "Recipient"),
    ("deleteAllMessageReactions", "user_id", "Option<UserId>"),
    (
        "deleteBusinessAccountGift",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("deleteBusinessAccountGift", "owned_gift_id", "OwnedGiftId"),
    (
        "deleteBusinessMessages",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("deleteBusinessMessages", "message_ids", "Vec<MessageId>"),
    ("deleteChatPhoto", "chat_id", "Recipient"),
    ("deleteChatStickerSet", "chat_id", "Recipient"),
    ("deleteEphemeralMessage", "chat_id", "Recipient"),
    ("deleteEphemeralMessage", "ephemeral_message_id", "i32"),
    ("deleteEphemeralMessage", "receiver_user_id", "UserId"),
    ("deleteForumTopic", "chat_id", "Recipient"),
    ("deleteForumTopic", "message_thread_id", "ThreadId"),
    ("deleteMessage", "chat_id", "Recipient"),
    ("deleteMessage", "message_id", "MessageId"),
    ("deleteMessageReaction", "actor_chat_id", "Option<ChatId>"),
    ("deleteMessageReaction", "chat_id", "Recipient"),
    ("deleteMessageReaction", "message_id", "MessageId"),
    ("deleteMessageReaction", "user_id", "Option<UserId>"),
    ("deleteMessages", "chat_id", "Recipient"),
    ("deleteMessages", "message_ids", "Vec<MessageId>"),
    (
        "deleteStory",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("deleteStory", "story_id", "StoryId"),
    ("editChatInviteLink", "chat_id", "Recipient"),
    ("editChatInviteLink", "member_limit", "Option<u32>"),
    ("editChatSubscriptionInviteLink", "chat_id", "Recipient"),
    ("editEphemeralMessageCaption", "chat_id", "Recipient"),
    ("editEphemeralMessageCaption", "ephemeral_message_id", "i32"),
    (
        "editEphemeralMessageCaption",
        "parse_mode",
        "Option<ParseMode>",
    ),
    ("editEphemeralMessageCaption", "receiver_user_id", "UserId"),
    ("editEphemeralMessageMedia", "chat_id", "Recipient"),
    ("editEphemeralMessageMedia", "ephemeral_message_id", "i32"),
    ("editEphemeralMessageMedia", "receiver_user_id", "UserId"),
    ("editEphemeralMessageReplyMarkup", "chat_id", "Recipient"),
    (
        "editEphemeralMessageReplyMarkup",
        "ephemeral_message_id",
        "i32",
    ),
    (
        "editEphemeralMessageReplyMarkup",
        "receiver_user_id",
        "UserId",
    ),
    ("editEphemeralMessageText", "chat_id", "Recipient"),
    ("editEphemeralMessageText", "ephemeral_message_id", "i32"),
    (
        "editEphemeralMessageText",
        "parse_mode",
        "Option<ParseMode>",
    ),
    ("editEphemeralMessageText", "receiver_user_id", "UserId"),
    ("editForumTopic", "chat_id", "Recipient"),
    (
        "editForumTopic",
        "icon_custom_emoji_id",
        "Option<CustomEmojiId>",
    ),
    ("editForumTopic", "message_thread_id", "ThreadId"),
    ("editGeneralForumTopic", "chat_id", "Recipient"),
    (
        "editMessageCaption",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("editMessageCaption", "chat_id", "Recipient"),
    ("editMessageCaption", "message_id", "MessageId"),
    ("editMessageCaption", "parse_mode", "Option<ParseMode>"),
    (
        "editMessageChecklist",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("editMessageChecklist", "chat_id", "ChatId"),
    ("editMessageChecklist", "message_id", "MessageId"),
    (
        "editMessageChecklist",
        "reply_markup",
        "Option<ReplyMarkup>",
    ),
    (
        "editMessageLiveLocation",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("editMessageLiveLocation", "chat_id", "Recipient"),
    ("editMessageLiveLocation", "heading", "Option<u16>"),
    (
        "editMessageLiveLocation",
        "live_period",
        "Option<LivePeriod>",
    ),
    ("editMessageLiveLocation", "message_id", "MessageId"),
    (
        "editMessageLiveLocation",
        "proximity_alert_radius",
        "Option<u32>",
    ),
    (
        "editMessageLiveLocation",
        "reply_markup",
        "Option<ReplyMarkup>",
    ),
    (
        "editMessageMedia",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("editMessageMedia", "chat_id", "Recipient"),
    ("editMessageMedia", "message_id", "MessageId"),
    (
        "editMessageReplyMarkup",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("editMessageReplyMarkup", "chat_id", "Recipient"),
    ("editMessageReplyMarkup", "message_id", "MessageId"),
    (
        "editMessageText",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("editMessageText", "chat_id", "Recipient"),
    ("editMessageText", "message_id", "MessageId"),
    ("editMessageText", "parse_mode", "Option<ParseMode>"),
    ("editMessageText", "text", "String"),
    ("editMessageWidgetData", "chat_id", "Recipient"),
    ("editMessageWidgetData", "message_id", "MessageId"),
    (
        "editStory",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("editStory", "parse_mode", "Option<ParseMode>"),
    ("editStory", "story_id", "StoryId"),
    (
        "editUserStarSubscription",
        "telegram_payment_charge_id",
        "TelegramTransactionId",
    ),
    ("editUserStarSubscription", "user_id", "UserId"),
    ("exportChatInviteLink", "chat_id", "Recipient"),
    ("forwardMessage", "chat_id", "Recipient"),
    (
        "forwardMessage",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("forwardMessage", "from_chat_id", "Recipient"),
    ("forwardMessage", "message_effect_id", "Option<EffectId>"),
    ("forwardMessage", "message_id", "MessageId"),
    ("forwardMessage", "message_thread_id", "Option<ThreadId>"),
    ("forwardMessage", "video_start_timestamp", "Option<Seconds>"),
    ("forwardMessages", "chat_id", "Recipient"),
    (
        "forwardMessages",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("forwardMessages", "from_chat_id", "Recipient"),
    ("forwardMessages", "message_ids", "Vec<MessageId>"),
    ("forwardMessages", "message_thread_id", "Option<ThreadId>"),
    (
        "getBusinessAccountGifts",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("getBusinessAccountGifts", "limit", "Option<u8>"),
    (
        "getBusinessAccountStarBalance",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    (
        "getBusinessConnection",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("getChat", "chat_id", "Recipient"),
    ("getChatAdministrators", "chat_id", "Recipient"),
    ("getChatGifts", "chat_id", "Recipient"),
    ("getChatGifts", "limit", "Option<u8>"),
    ("getChatMember", "chat_id", "Recipient"),
    ("getChatMember", "user_id", "UserId"),
    ("getChatMemberCount", "chat_id", "Recipient"),
    ("getChatMenuButton", "chat_id", "Option<ChatId>"),
    (
        "getCustomEmojiStickers",
        "custom_emoji_ids",
        "Vec<CustomEmojiId>",
    ),
    ("getFile", "file_id", "FileId"),
    ("getGameHighScores", "user_id", "UserId"),
    ("getManagedBotAccessSettings", "user_id", "UserId"),
    ("getManagedBotToken", "user_id", "UserId"),
    ("getStarTransactions", "limit", "Option<u8>"),
    ("getStarTransactions", "offset", "Option<u32>"),
    (
        "getUpdates",
        "allowed_updates",
        "Option<Vec<AllowedUpdate>>",
    ),
    ("getUpdates", "limit", "Option<u8>"),
    ("getUpdates", "timeout", "Option<u32>"),
    ("getUserChatBoosts", "chat_id", "Recipient"),
    ("getUserChatBoosts", "user_id", "UserId"),
    ("getUserGifts", "limit", "Option<u8>"),
    ("getUserGifts", "user_id", "UserId"),
    ("getUserPersonalChatMessages", "limit", "u8"),
    ("getUserPersonalChatMessages", "user_id", "UserId"),
    ("getUserProfileAudios", "limit", "Option<u8>"),
    ("getUserProfileAudios", "offset", "Option<u32>"),
    ("getUserProfileAudios", "user_id", "UserId"),
    ("getUserProfilePhotos", "limit", "Option<u8>"),
    ("getUserProfilePhotos", "offset", "Option<u32>"),
    ("getUserProfilePhotos", "user_id", "UserId"),
    ("giftPremiumSubscription", "month_count", "u8"),
    ("giftPremiumSubscription", "star_count", "u32"),
    (
        "giftPremiumSubscription",
        "text_parse_mode",
        "Option<ParseMode>",
    ),
    ("giftPremiumSubscription", "user_id", "UserId"),
    ("hideGeneralForumTopic", "chat_id", "Recipient"),
    ("leaveChat", "chat_id", "Recipient"),
    (
        "pinChatMessage",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("pinChatMessage", "chat_id", "Recipient"),
    ("pinChatMessage", "message_id", "MessageId"),
    ("postStory", "active_period", "Seconds"),
    (
        "postStory",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("postStory", "parse_mode", "Option<ParseMode>"),
    ("promoteChatMember", "chat_id", "Recipient"),
    ("promoteChatMember", "user_id", "UserId"),
    (
        "readBusinessMessage",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("readBusinessMessage", "chat_id", "ChatId"),
    ("readBusinessMessage", "message_id", "MessageId"),
    (
        "refundStarPayment",
        "telegram_payment_charge_id",
        "TelegramTransactionId",
    ),
    ("refundStarPayment", "user_id", "UserId"),
    (
        "removeBusinessAccountProfilePhoto",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("removeChatVerification", "chat_id", "Recipient"),
    ("removeUserVerification", "user_id", "UserId"),
    ("reopenForumTopic", "chat_id", "Recipient"),
    ("reopenForumTopic", "message_thread_id", "ThreadId"),
    ("reopenGeneralForumTopic", "chat_id", "Recipient"),
    ("replaceManagedBotToken", "user_id", "UserId"),
    ("replaceStickerInSet", "user_id", "UserId"),
    ("repostStory", "active_period", "Seconds"),
    (
        "repostStory",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("repostStory", "from_chat_id", "ChatId"),
    ("repostStory", "from_story_id", "StoryId"),
    ("restrictChatMember", "chat_id", "Recipient"),
    ("restrictChatMember", "until_date", "Option<u64>"),
    ("restrictChatMember", "user_id", "UserId"),
    ("revokeChatInviteLink", "chat_id", "Recipient"),
    ("savePreparedInlineMessage", "user_id", "UserId"),
    ("savePreparedKeyboardButton", "user_id", "UserId"),
    ("sendAnimation", "animation", "InputFile"),
    (
        "sendAnimation",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendAnimation", "chat_id", "Option<Recipient>"),
    (
        "sendAnimation",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("sendAnimation", "duration", "Option<u32>"),
    ("sendAnimation", "height", "Option<u32>"),
    ("sendAnimation", "message_effect_id", "Option<EffectId>"),
    ("sendAnimation", "message_thread_id", "Option<ThreadId>"),
    ("sendAnimation", "parse_mode", "Option<ParseMode>"),
    ("sendAnimation", "reply_markup", "Option<ReplyMarkup>"),
    ("sendAnimation", "thumbnail", "Option<InputFile>"),
    ("sendAnimation", "width", "Option<u32>"),
    ("sendAudio", "audio", "InputFile"),
    (
        "sendAudio",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendAudio", "chat_id", "Option<Recipient>"),
    ("sendAudio", "direct_messages_topic_id", "Option<TopicId>"),
    ("sendAudio", "duration", "Option<u32>"),
    ("sendAudio", "message_effect_id", "Option<EffectId>"),
    ("sendAudio", "message_thread_id", "Option<ThreadId>"),
    ("sendAudio", "parse_mode", "Option<ParseMode>"),
    ("sendAudio", "reply_markup", "Option<ReplyMarkup>"),
    ("sendAudio", "thumbnail", "Option<InputFile>"),
    ("sendChatAction", "action", "ChatAction"),
    (
        "sendChatAction",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendChatAction", "chat_id", "Recipient"),
    ("sendChatAction", "message_thread_id", "Option<ThreadId>"),
    ("sendChatJoinRequestWebApp", "web_app_url", "Url"),
    (
        "sendChecklist",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("sendChecklist", "chat_id", "ChatId"),
    ("sendChecklist", "message_effect_id", "Option<EffectId>"),
    ("sendChecklist", "reply_markup", "Option<ReplyMarkup>"),
    (
        "sendContact",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendContact", "chat_id", "Option<Recipient>"),
    ("sendContact", "direct_messages_topic_id", "Option<TopicId>"),
    ("sendContact", "message_effect_id", "Option<EffectId>"),
    ("sendContact", "message_thread_id", "Option<ThreadId>"),
    ("sendContact", "reply_markup", "Option<ReplyMarkup>"),
    (
        "sendDice",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendDice", "chat_id", "Recipient"),
    ("sendDice", "direct_messages_topic_id", "Option<TopicId>"),
    ("sendDice", "emoji", "Option<DiceEmoji>"),
    ("sendDice", "message_effect_id", "Option<EffectId>"),
    ("sendDice", "message_thread_id", "Option<ThreadId>"),
    ("sendDice", "reply_markup", "Option<ReplyMarkup>"),
    (
        "sendDocument",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendDocument", "chat_id", "Option<Recipient>"),
    (
        "sendDocument",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("sendDocument", "document", "InputFile"),
    ("sendDocument", "message_effect_id", "Option<EffectId>"),
    ("sendDocument", "message_thread_id", "Option<ThreadId>"),
    ("sendDocument", "parse_mode", "Option<ParseMode>"),
    ("sendDocument", "reply_markup", "Option<ReplyMarkup>"),
    ("sendDocument", "thumbnail", "Option<InputFile>"),
    (
        "sendGame",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendGame", "chat_id", "ChatId"),
    ("sendGame", "message_effect_id", "Option<EffectId>"),
    ("sendGame", "message_thread_id", "Option<ThreadId>"),
    ("sendGame", "reply_markup", "Option<ReplyMarkup>"),
    ("sendGift", "gift_id", "GiftId"),
    ("sendGift", "text_parse_mode", "Option<ParseMode>"),
    ("sendGift", "user_id", "UserId"),
    ("sendInvoice", "chat_id", "Recipient"),
    ("sendInvoice", "direct_messages_topic_id", "Option<TopicId>"),
    ("sendInvoice", "max_tip_amount", "Option<u32>"),
    ("sendInvoice", "message_effect_id", "Option<EffectId>"),
    ("sendInvoice", "message_thread_id", "Option<ThreadId>"),
    ("sendInvoice", "photo_height", "Option<u32>"),
    ("sendInvoice", "photo_size", "Option<u32>"),
    ("sendInvoice", "photo_width", "Option<u32>"),
    ("sendInvoice", "suggested_tip_amounts", "Option<Vec<u32>>"),
    (
        "sendLivePhoto",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendLivePhoto", "chat_id", "Option<Recipient>"),
    (
        "sendLivePhoto",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("sendLivePhoto", "live_photo", "InputFile"),
    ("sendLivePhoto", "message_effect_id", "Option<EffectId>"),
    ("sendLivePhoto", "message_thread_id", "Option<ThreadId>"),
    ("sendLivePhoto", "parse_mode", "Option<ParseMode>"),
    ("sendLivePhoto", "photo", "InputFile"),
    ("sendLivePhoto", "reply_markup", "Option<ReplyMarkup>"),
    (
        "sendLocation",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendLocation", "chat_id", "Option<Recipient>"),
    (
        "sendLocation",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("sendLocation", "heading", "Option<u16>"),
    ("sendLocation", "live_period", "Option<LivePeriod>"),
    ("sendLocation", "message_effect_id", "Option<EffectId>"),
    ("sendLocation", "message_thread_id", "Option<ThreadId>"),
    ("sendLocation", "proximity_alert_radius", "Option<u32>"),
    ("sendLocation", "reply_markup", "Option<ReplyMarkup>"),
    (
        "sendMediaGroup",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendMediaGroup", "chat_id", "Recipient"),
    (
        "sendMediaGroup",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("sendMediaGroup", "media", "Vec<InputMedia>"),
    ("sendMediaGroup", "message_effect_id", "Option<EffectId>"),
    ("sendMediaGroup", "message_thread_id", "Option<ThreadId>"),
    (
        "sendMessage",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendMessage", "chat_id", "Option<Recipient>"),
    ("sendMessage", "direct_messages_topic_id", "Option<TopicId>"),
    ("sendMessage", "message_effect_id", "Option<EffectId>"),
    ("sendMessage", "message_thread_id", "Option<ThreadId>"),
    ("sendMessage", "parse_mode", "Option<ParseMode>"),
    ("sendMessage", "reply_markup", "Option<ReplyMarkup>"),
    ("sendMessageDraft", "chat_id", "UserId"),
    ("sendMessageDraft", "draft_id", "i32"),
    ("sendMessageDraft", "message_thread_id", "Option<ThreadId>"),
    ("sendMessageDraft", "parse_mode", "Option<ParseMode>"),
    (
        "sendPaidMedia",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendPaidMedia", "chat_id", "Recipient"),
    (
        "sendPaidMedia",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("sendPaidMedia", "message_thread_id", "Option<ThreadId>"),
    ("sendPaidMedia", "parse_mode", "Option<ParseMode>"),
    ("sendPaidMedia", "reply_markup", "Option<ReplyMarkup>"),
    ("sendPaidMedia", "star_count", "u32"),
    (
        "sendPhoto",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendPhoto", "chat_id", "Option<Recipient>"),
    ("sendPhoto", "direct_messages_topic_id", "Option<TopicId>"),
    ("sendPhoto", "message_effect_id", "Option<EffectId>"),
    ("sendPhoto", "message_thread_id", "Option<ThreadId>"),
    ("sendPhoto", "parse_mode", "Option<ParseMode>"),
    ("sendPhoto", "photo", "InputFile"),
    ("sendPhoto", "reply_markup", "Option<ReplyMarkup>"),
    (
        "sendPoll",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendPoll", "chat_id", "Recipient"),
    ("sendPoll", "close_date", "Option<u64>"),
    ("sendPoll", "correct_option_ids", "Option<Vec<u8>>"),
    ("sendPoll", "description_parse_mode", "Option<ParseMode>"),
    ("sendPoll", "explanation_parse_mode", "Option<ParseMode>"),
    ("sendPoll", "message_effect_id", "Option<EffectId>"),
    ("sendPoll", "message_thread_id", "Option<ThreadId>"),
    ("sendPoll", "open_period", "Option<u32>"),
    ("sendPoll", "question_parse_mode", "Option<ParseMode>"),
    ("sendPoll", "reply_markup", "Option<ReplyMarkup>"),
    ("sendPoll", "type", "Option<PollType>"),
    (
        "sendRichMessage",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendRichMessage", "chat_id", "Option<Recipient>"),
    (
        "sendRichMessage",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("sendRichMessage", "message_effect_id", "Option<EffectId>"),
    ("sendRichMessage", "message_thread_id", "Option<ThreadId>"),
    ("sendRichMessage", "reply_markup", "Option<ReplyMarkup>"),
    ("sendRichMessageDraft", "chat_id", "UserId"),
    ("sendRichMessageDraft", "draft_id", "i32"),
    (
        "sendRichMessageDraft",
        "message_thread_id",
        "Option<ThreadId>",
    ),
    ("sendSharedWidget", "chat_id", "Recipient"),
    ("sendSharedWidget", "message_effect_id", "Option<EffectId>"),
    ("sendSharedWidget", "message_thread_id", "Option<ThreadId>"),
    ("sendSharedWidget", "parse_mode", "Option<ParseMode>"),
    ("sendSharedWidget", "reply_markup", "Option<ReplyMarkup>"),
    (
        "sendSticker",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendSticker", "chat_id", "Option<Recipient>"),
    ("sendSticker", "direct_messages_topic_id", "Option<TopicId>"),
    ("sendSticker", "message_effect_id", "Option<EffectId>"),
    ("sendSticker", "message_thread_id", "Option<ThreadId>"),
    ("sendSticker", "reply_markup", "Option<ReplyMarkup>"),
    ("sendSticker", "sticker", "InputFile"),
    (
        "sendVenue",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendVenue", "chat_id", "Option<Recipient>"),
    ("sendVenue", "direct_messages_topic_id", "Option<TopicId>"),
    ("sendVenue", "message_effect_id", "Option<EffectId>"),
    ("sendVenue", "message_thread_id", "Option<ThreadId>"),
    ("sendVenue", "reply_markup", "Option<ReplyMarkup>"),
    (
        "sendVideo",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendVideo", "chat_id", "Option<Recipient>"),
    ("sendVideo", "cover", "Option<InputFile>"),
    ("sendVideo", "direct_messages_topic_id", "Option<TopicId>"),
    ("sendVideo", "duration", "Option<u32>"),
    ("sendVideo", "height", "Option<u32>"),
    ("sendVideo", "message_effect_id", "Option<EffectId>"),
    ("sendVideo", "message_thread_id", "Option<ThreadId>"),
    ("sendVideo", "parse_mode", "Option<ParseMode>"),
    ("sendVideo", "reply_markup", "Option<ReplyMarkup>"),
    ("sendVideo", "start_timestamp", "Option<Seconds>"),
    ("sendVideo", "thumbnail", "Option<InputFile>"),
    ("sendVideo", "video", "InputFile"),
    ("sendVideo", "width", "Option<u32>"),
    (
        "sendVideoNote",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendVideoNote", "chat_id", "Option<Recipient>"),
    (
        "sendVideoNote",
        "direct_messages_topic_id",
        "Option<TopicId>",
    ),
    ("sendVideoNote", "duration", "Option<u32>"),
    ("sendVideoNote", "length", "Option<u32>"),
    ("sendVideoNote", "message_effect_id", "Option<EffectId>"),
    ("sendVideoNote", "message_thread_id", "Option<ThreadId>"),
    ("sendVideoNote", "reply_markup", "Option<ReplyMarkup>"),
    ("sendVideoNote", "thumbnail", "Option<InputFile>"),
    ("sendVideoNote", "video_note", "InputFile"),
    (
        "sendVoice",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("sendVoice", "chat_id", "Option<Recipient>"),
    ("sendVoice", "direct_messages_topic_id", "Option<TopicId>"),
    ("sendVoice", "duration", "Option<u32>"),
    ("sendVoice", "message_effect_id", "Option<EffectId>"),
    ("sendVoice", "message_thread_id", "Option<ThreadId>"),
    ("sendVoice", "parse_mode", "Option<ParseMode>"),
    ("sendVoice", "reply_markup", "Option<ReplyMarkup>"),
    ("sendVoice", "voice", "InputFile"),
    ("sendWidget", "chat_id", "Recipient"),
    ("sendWidget", "message_effect_id", "Option<EffectId>"),
    ("sendWidget", "message_thread_id", "Option<ThreadId>"),
    ("sendWidget", "parse_mode", "Option<ParseMode>"),
    ("sendWidget", "reply_markup", "Option<ReplyMarkup>"),
    (
        "setBusinessAccountBio",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    (
        "setBusinessAccountGiftSettings",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    (
        "setBusinessAccountName",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    (
        "setBusinessAccountProfilePhoto",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    (
        "setBusinessAccountUsername",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("setChatAdministratorCustomTitle", "chat_id", "Recipient"),
    ("setChatAdministratorCustomTitle", "user_id", "UserId"),
    ("setChatDescription", "chat_id", "Recipient"),
    ("setChatMemberTag", "chat_id", "Recipient"),
    ("setChatMemberTag", "user_id", "UserId"),
    ("setChatMenuButton", "chat_id", "Option<ChatId>"),
    ("setChatPermissions", "chat_id", "Recipient"),
    ("setChatPhoto", "chat_id", "Recipient"),
    ("setChatStickerSet", "chat_id", "Recipient"),
    ("setChatTitle", "chat_id", "Recipient"),
    (
        "setCustomEmojiStickerSetThumbnail",
        "custom_emoji_id",
        "Option<CustomEmojiId>",
    ),
    ("setGameScore", "chat_id", "u32"),
    ("setGameScore", "message_id", "MessageId"),
    ("setGameScore", "score", "u64"),
    ("setGameScore", "user_id", "UserId"),
    (
        "setManagedBotAccessSettings",
        "added_user_ids",
        "Option<Vec<UserId>>",
    ),
    ("setManagedBotAccessSettings", "user_id", "UserId"),
    ("setMessageReaction", "chat_id", "Recipient"),
    ("setMessageReaction", "message_id", "MessageId"),
    (
        "setMySettings",
        "callback_query_mode",
        "Option<CallbackQueryMode>",
    ),
    (
        "setMySettings",
        "inline_feedback_share_denominator",
        "Option<u16>",
    ),
    ("setPassportDataErrors", "user_id", "UserId"),
    ("setStickerPositionInSet", "position", "u32"),
    ("setStickerSetThumbnail", "format", "StickerFormat"),
    ("setStickerSetThumbnail", "thumbnail", "Option<InputFile>"),
    ("setStickerSetThumbnail", "user_id", "UserId"),
    (
        "setUserEmojiStatus",
        "emoji_status_custom_emoji_id",
        "Option<CustomEmojiId>",
    ),
    ("setUserEmojiStatus", "user_id", "UserId"),
    (
        "setWebhook",
        "allowed_updates",
        "Option<Vec<AllowedUpdate>>",
    ),
    ("setWebhook", "max_connections", "Option<u8>"),
    (
        "stopMessageLiveLocation",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("stopMessageLiveLocation", "chat_id", "Recipient"),
    ("stopMessageLiveLocation", "message_id", "MessageId"),
    (
        "stopMessageLiveLocation",
        "reply_markup",
        "Option<ReplyMarkup>",
    ),
    (
        "stopPoll",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("stopPoll", "chat_id", "Recipient"),
    ("stopPoll", "message_id", "MessageId"),
    (
        "transferBusinessAccountStars",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("transferBusinessAccountStars", "star_count", "u32"),
    (
        "transferGift",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("transferGift", "new_owner_chat_id", "ChatId"),
    ("transferGift", "owned_gift_id", "OwnedGiftId"),
    ("transferGift", "star_count", "Option<u32>"),
    ("unbanChatMember", "chat_id", "Recipient"),
    ("unbanChatMember", "user_id", "UserId"),
    ("unbanChatSenderChat", "chat_id", "Recipient"),
    ("unbanChatSenderChat", "sender_chat_id", "ChatId"),
    ("unhideGeneralForumTopic", "chat_id", "Recipient"),
    ("unpinAllChatMessages", "chat_id", "Recipient"),
    ("unpinAllForumTopicMessages", "chat_id", "Recipient"),
    (
        "unpinAllForumTopicMessages",
        "message_thread_id",
        "ThreadId",
    ),
    ("unpinAllGeneralForumTopicMessages", "chat_id", "Recipient"),
    (
        "unpinChatMessage",
        "business_connection_id",
        "Option<BusinessConnectionId>",
    ),
    ("unpinChatMessage", "chat_id", "Recipient"),
    ("unpinChatMessage", "message_id", "Option<MessageId>"),
    (
        "upgradeGift",
        "business_connection_id",
        "BusinessConnectionId",
    ),
    ("upgradeGift", "owned_gift_id", "OwnedGiftId"),
    ("upgradeGift", "star_count", "Option<u32>"),
    ("uploadStickerFile", "sticker_format", "StickerFormat"),
    ("uploadStickerFile", "user_id", "UserId"),
    ("verifyChat", "chat_id", "Recipient"),
    (
        "verifyChat",
        "custom_description_parse_mode",
        "Option<ParseMode>",
    ),
    (
        "verifyUser",
        "custom_description_parse_mode",
        "Option<ParseMode>",
    ),
    ("verifyUser", "user_id", "UserId"),
];

/// Pinned `return_ty` override values (rendered `Type`).
pub const RETURN_TY_PINS: &[(&str, &str)] = &[
    ("editMessageCaption", "Message"),
    ("editMessageLiveLocation", "Message"),
    ("editMessageMedia", "Message"),
    ("editMessageReplyMarkup", "Message"),
    ("editMessageText", "Message"),
    ("getChatMemberCount", "u32"),
    ("setGameScore", "Message"),
    ("stopMessageLiveLocation", "Message"),
];

/// Optional params whose override is intentionally bare
/// (conditional-required pairs gated by profile validation hooks).
pub const CONDITIONAL_BARE_OVERRIDES: &[(&str, &str)] = &[
    ("editMessageCaption", "chat_id"),
    ("editMessageCaption", "message_id"),
    ("editMessageLiveLocation", "chat_id"),
    ("editMessageLiveLocation", "message_id"),
    ("editMessageMedia", "chat_id"),
    ("editMessageMedia", "message_id"),
    ("editMessageReplyMarkup", "chat_id"),
    ("editMessageReplyMarkup", "message_id"),
    ("editMessageText", "chat_id"),
    ("editMessageText", "message_id"),
    ("editMessageText", "text"),
    ("editMessageWidgetData", "chat_id"),
    ("editMessageWidgetData", "message_id"),
    ("sendGift", "user_id"),
    ("setGameScore", "chat_id"),
    ("setGameScore", "message_id"),
    ("stopMessageLiveLocation", "chat_id"),
    ("stopMessageLiveLocation", "message_id"),
];

fn inline_markup_method(name: &str) -> bool {
    matches!(
        name,
        "sendChecklist"
            | "editMessageChecklist"
            | "sendGame"
            | "editMessageLiveLocation"
            | "stopMessageLiveLocation"
    )
}

// These audit-only wire rules are intentionally not used to insert runtime
// validation or to switch public Rust types. Missing/changed provenance facts
// nevertheless must fail the generation gate before output is written.
fn check_documented_numeric_rules(contract: &Contract) -> Result<(), String> {
    const RULES: &[(&str, &str, &[&str])] = &[
        (
            "setWebhook",
            "max_connections",
            &["IntegerRangeWhen { min: 1, max: 100, condition: HostedBotApi }"],
        ),
        (
            "createInvoiceLink",
            "subscription_period",
            &[
                "RequiresStringFieldValue { name: \"currency\", value: \"XTR\" }",
                "RequiresSiblingSumAtMost { name: \"prices\", item_field: \"amount\", max: 10000 }",
            ],
        ),
        (
            "sendLocation",
            "live_period",
            &[
                "IntegerRangeOrSpecial { min: 60, max: 86400, special: 2147483647, ephemeral_only: Some(0) }",
            ],
        ),
        (
            "InlineQueryResultLocation",
            "live_period",
            &[
                "IntegerRangeOrSpecial { min: 60, max: 86400, special: 2147483647, ephemeral_only: None }",
            ],
        ),
        (
            "InputLocationMessageContent",
            "live_period",
            &[
                "IntegerRangeOrSpecial { min: 60, max: 86400, special: 2147483647, ephemeral_only: None }",
            ],
        ),
        (
            "SuggestedPostPrice",
            "amount",
            &[
                "IntegerRangeWhen { min: 5, max: 100000, condition: StringField { name: \"currency\", value: \"XTR\" } }",
                "IntegerRangeWhen { min: 10000000, max: 10000000000000, condition: StringField { name: \"currency\", value: \"TON\" } }",
            ],
        ),
    ];
    for &(owner, name, lo, hi, _) in DOCUMENTED_OBJECT_RANGE_PINS {
        let field = contract
            .objects
            .iter()
            .find(|object| object.name == owner)
            .and_then(|object| match &object.kind {
                ObjectKind::Struct(fields) => fields.iter().find(|field| field.name == name),
                _ => None,
            })
            .ok_or_else(|| {
                format!("build_schema: {owner}.{name}: documented range field missing")
            })?;
        if !matches_documented_object_range(owner, field) {
            return Err(format!(
                "build_schema: {owner}.{name}: expected reviewed bounds {lo}..={hi}, got {:?}",
                field.ty
            ));
        }
    }
    for &(owner, name, expected) in RULES {
        let fields = contract
            .methods
            .iter()
            .find(|method| method.name == owner)
            .map(|method| method.args.as_slice())
            .or_else(|| {
                match &contract
                    .objects
                    .iter()
                    .find(|object| object.name == owner)?
                    .kind
                {
                    ObjectKind::Struct(fields) => Some(fields.as_slice()),
                    _ => None,
                }
            });
        let Some(field) = fields.and_then(|fields| fields.iter().find(|field| field.name == name))
        else {
            return Err(format!(
                "build_schema: {owner}.{name}: documented numeric field missing"
            ));
        };
        if !matches!(field.ty, Ty::Int { .. }) || field.rules != expected {
            return Err(format!(
                "build_schema: {owner}.{name}: numeric IR rules {:?} != documented {expected:?}",
                field.rules,
            ));
        }
    }
    Ok(())
}

// The historical checkout uses narrow tips. The release opts into the wide
// layout with all four explicit overrides; never accept a partially migrated pair.
const WIDE_INVOICE_TIP_PINS: &[(&str, &str, &str)] = &[
    ("createInvoiceLink", "max_tip_amount", "Option<u64>"),
    (
        "createInvoiceLink",
        "suggested_tip_amounts",
        "Option<Vec<u64>>",
    ),
    ("sendInvoice", "max_tip_amount", "Option<u64>"),
    ("sendInvoice", "suggested_tip_amounts", "Option<Vec<u64>>"),
];

pub fn build_schema(
    contract: &Contract,
    profile: &TeloxideProfile,
) -> Result<(Schema, Vec<String>), String> {
    if profile.documented_numeric_domains {
        check_documented_numeric_rules(contract)?;
    }
    let wide_tip_count = WIDE_INVOICE_TIP_PINS
        .iter()
        .filter(|(method, param, pin)| {
            profile
                .methods
                .get(*method)
                .and_then(|entry| entry.param_ty.get(*param))
                .is_some_and(|ty| ty.to_string() == *pin)
        })
        .count();
    let wide_invoice_tips = wide_tip_count == WIDE_INVOICE_TIP_PINS.len();
    if wide_tip_count != 0 && !wide_invoice_tips {
        return Err(
            "build_schema: invoice tip width must agree across both methods and fields".into(),
        );
    }

    // Profile consistency: a sibling pointer must resolve to a
    // synthetic method, otherwise descriptions silently fall back.
    for (mname, ov) in &profile.methods {
        if let Some(sib) = &ov.sibling {
            if !profile.synthetic_methods.contains_key(sib) {
                return Err(format!(
                    "method {mname}: sibling {sib:?} has no synthetic_methods entry"
                ));
            }
        }
    }
    let mut fallbacks: Vec<String> = Vec::new();

    // Sibling params must match exactly, docs included (ron_check):
    // for params shared with a synthetic sibling, reuse its descr.
    let sibling_descr: BTreeMap<String, BTreeMap<String, Doc>> = profile
        .synthetic_methods
        .iter()
        .map(|(mname, spec)| {
            (
                mname.clone(),
                spec.params
                    .iter()
                    .map(|p| (p.name.clone(), p.descr.clone()))
                    .collect(),
            )
        })
        .collect();

    let doc_ctx = {
        let mut payloads: BTreeSet<String> = contract
            .methods
            .iter()
            .map(|m| to_pascal(&m.name))
            .collect();
        for spec in profile.synthetic_methods.values() {
            payloads.insert(spec.names[1].clone());
        }
        let types: BTreeSet<String> = contract
            .objects
            .iter()
            .filter(|o| matches!(o.kind, ObjectKind::Struct(_)))
            .map(|o| o.name.clone())
            .collect();
        DocLinkContext {
            payloads,
            types,
            deny_types: profile.doc_link_deny_types.iter().cloned().collect(),
            keep_keys: profile.doc_patch_link_keys.iter().cloned().collect(),
        }
    };

    // Stale override detection: every profile method override must
    // reference an existing contract method.
    {
        let contract_method_names: std::collections::BTreeSet<&str> =
            contract.methods.iter().map(|m| m.name.as_str()).collect();
        for key in profile.methods.keys() {
            if !contract_method_names.contains(key.as_str()) {
                return Err(format!(
                    "build_schema: profile method override {key} has no contract method (stale)"
                ));
            }
        }
        for (mname, dest) in &profile.destination_overrides {
            let method = contract
                .methods
                .iter()
                .find(|m| &m.name == mname)
                .ok_or_else(|| {
                    format!("build_schema: destination override for unknown method {mname} (stale)")
                })?;
            for drop in &dest.drop {
                if !method.args.iter().any(|a| &a.name == drop) {
                    return Err(format!(
                        "build_schema: destination drop {mname}.{drop} has no contract arg (stale)"
                    ));
                }
            }
        }
    }
    // API version agreement between contract and profile.
    {
        let normalize_ver = |v: &str| -> String {
            let mut parts: Vec<&str> = v.split('.').collect();
            while parts.len() > 2 && parts.last() == Some(&"0") {
                parts.pop();
            }
            parts.join(".")
        };
        if normalize_ver(&contract.api_version) != normalize_ver(&profile.api_version.ver) {
            return Err(format!(
                "build_schema: contract api_version {:?} != profile {:?} (version drift)",
                contract.api_version, profile.api_version.ver
            ));
        }
        if let Some(recent) = &contract.recent_changes {
            // recent is YYYY-MM-DD; profile date is "Month D, YYYY".
            let months = [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ];
            let mut parts = recent.split('-');
            let (y, m, d) = (
                parts.next().unwrap_or(""),
                parts.next().unwrap_or(""),
                parts.next().unwrap_or(""),
            );
            let month_num: usize = m.parse().map_err(|_| {
                format!("build_schema: contract recent_changes {recent:?} is not YYYY-MM-DD")
            })?;
            if !(1..=12).contains(&month_num) {
                return Err(format!(
                    "build_schema: contract recent_changes {recent:?} has invalid month"
                ));
            }
            let expect = format!(
                "{} {}, {}",
                months[month_num - 1],
                d.trim_start_matches('0'),
                y
            );
            if profile.api_version.date != expect {
                return Err(format!(
                    "build_schema: profile api_version.date {:?} != contract recent_changes {:?} ({expect})",
                    profile.api_version.date, recent
                ));
            }
        }
    }

    let mut methods = Vec::new();
    // Strict pin consumption tracking (reverse direction: every
    // pin entry must be consumed by a present contract element).
    let mut consumed_params: std::collections::BTreeSet<(String, String)> =
        std::collections::BTreeSet::new();
    let mut consumed_returns: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    let mut consumed_synthetic: std::collections::BTreeSet<(String, String)> =
        std::collections::BTreeSet::new();
    let mut consumed_dest: std::collections::BTreeSet<(String, String)> =
        std::collections::BTreeSet::new();
    let mut consumed_param_ty_pins: std::collections::BTreeSet<(String, String)> =
        std::collections::BTreeSet::new();
    let mut consumed_return_ty_pins: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    for method in &contract.methods {
        let empty_ov = MethodOverride::default();
        let ov = profile.methods.get(&method.name).unwrap_or(&empty_ov);
        let dest_ov = profile.destination_overrides.get(&method.name);

        if profile.strict_pins {
            let sig = param_signature(&method.return_ty);
            match RETURN_PARAM_PINS.iter().find(|(m, _)| *m == method.name) {
                Some((_, pin)) if *pin == sig => {
                    consumed_returns.insert(method.name.clone());
                }
                other => {
                    return Err(format!(
                        "build_schema: {}.<return>: return signature {sig} != pinned {:?} (strict pins)",
                        method.name,
                        other.map(|(_, p)| *p)
                    ));
                }
            }
        }
        let return_ty = match &ov.return_ty {
            Some(t) => {
                check_override_precondition(
                    &format!("{}.<return>", method.name),
                    &method.name,
                    "<return>",
                    &method.return_ty,
                    true,
                    t,
                    profile,
                )?;
                match RETURN_TY_PINS.iter().find(|(m, _)| *m == method.name) {
                    Some((_, pin)) => {
                        consumed_return_ty_pins.insert(method.name.clone());
                        if t.to_string() != *pin {
                            return Err(format!(
                                "build_schema: {}.<return>: return_ty override {t} != pinned {pin}",
                                method.name
                            ));
                        }
                    }
                    None => {
                        if profile.strict_pins {
                            return Err(format!(
                                "build_schema: {}.<return>: return_ty override has no pin entry (strict pins)",
                                method.name
                            ));
                        }
                    }
                }
                t.clone()
            }
            None => dom_base(
                &method.return_ty,
                &format!("{}.<return>", method.name),
                &mut fallbacks,
            ),
        };

        // Stale param_ty entries are errors, not silent ignores.
        for pname in ov.param_ty.keys() {
            if !method.args.iter().any(|a| &a.name == pname) {
                return Err(format!(
                    "build_schema: param_ty override {}.{} has no contract arg (stale)",
                    method.name, pname
                ));
            }
        }
        // Multipart profile entries must reference real params, and
        // a contract-multipart method must have an effective multipart
        // source after lowering: explicit profile fields, or an
        // InputFile-carrying arg type (incl. nested Checklist /
        // PaidMedia / RichMessage / InlineQueryResult payloads).
        // For the 11 composite-carrier methods in
        // MULTIPART_NON_AUTODETECT_METHODS, leaf autodetection
        // correctly yields non-multipart payloads (handwritten
        // `MultipartPayload` impls in the teloxide target for 7,
        // `JsonRequest` for 4 — see the const doc). Their profile
        // multipart list must stay empty; a non-empty list would
        // silently flip the wire format away from teloxide.
        if MULTIPART_NON_AUTODETECT_METHODS.contains(&method.name.as_str())
            && !ov.multipart.is_empty()
        {
            return Err(format!(
                "build_schema: {} is a non-autodetect multipart method; profile multipart list must be empty (teloxide wire parity)",
                method.name
            ));
        }
        for field in &ov.multipart {
            if !method.args.iter().any(|a| &a.name == field) {
                return Err(format!(
                    "build_schema: {}.multipart field {field} has no contract arg (stale)",
                    method.name
                ));
            }
        }
        if method.multipart && ov.multipart.is_empty() {
            let any_input_like = method.args.iter().any(|a| {
                let rendered = format!("{:?}", a.ty);
                rendered.contains("Input")
                    || rendered.contains("Checklist")
                    || rendered.contains("PaidMedia")
                    || rendered.contains("RichMessage")
                    || rendered.contains("InlineQueryResult")
            });
            if !any_input_like {
                return Err(format!(
                    "build_schema: {} is multipart in contract but has no multipart fields and no Input-like arg (effective multipart empty)",
                    method.name
                ));
            }
        }
        let drop_params: BTreeSet<String> = dest_ov
            .map(|d| d.drop.iter().cloned().collect())
            .unwrap_or_default();
        let has_sibling = ov.sibling.is_some();
        let mut params = Vec::new();
        for arg in &method.args {
            let pname = arg.name.clone();
            if profile.strict_pins {
                // Every param (incl. dropped/hidden ones) sig-checked.
                let sig = format!(
                    "{}|{}",
                    param_signature(&arg.ty),
                    if arg.required { "req" } else { "opt" }
                );
                match method_parameter_pin(&method.name, &pname, profile) {
                    Some(pin) if pin == sig => {
                        consumed_params.insert((method.name.clone(), pname.clone()));
                    }
                    other => {
                        return Err(format!(
                            "build_schema: {}.{}: param signature {sig} != pinned {:?} (strict pins)",
                            method.name, pname, other
                        ));
                    }
                }
            }
            if drop_params.contains(&pname) || (has_sibling && pname == "inline_message_id") {
                if ov.param_ty.contains_key(&pname) {
                    return Err(format!(
                        "build_schema: {}.{}: param_ty override on a dropped/hidden param (dead override, exact consumption)",
                        method.name, pname
                    ));
                }
                continue;
            }
            // patch_ty intentionally NOT applied here (see patch.rs
            // application in get_schema, exactly once).
            let ty = match ov.param_ty.get(&pname) {
                Some(_)
                    if profile.derive_inline_reply_markup
                        && pname == "reply_markup"
                        && inline_markup_method(&method.name) =>
                {
                    return Err(format!(
                        "{}.reply_markup must be derived from IR",
                        method.name
                    ));
                }
                None if profile.derive_inline_reply_markup
                    && pname == "reply_markup"
                    && inline_markup_method(&method.name) =>
                {
                    let ty = dom_base(
                        &arg.ty,
                        &format!("{}.reply_markup", method.name),
                        &mut fallbacks,
                    );
                    if arg.required || ty != Type::RawTy("InlineKeyboardMarkup".into()) {
                        return Err(format!(
                            "{}.reply_markup must be optional InlineKeyboardMarkup in IR",
                            method.name
                        ));
                    }
                    consumed_param_ty_pins.insert((method.name.clone(), pname.clone()));
                    Type::Option(Box::new(ty))
                }
                Some(t) => {
                    check_override_precondition(
                        &format!("{}.{}", method.name, pname),
                        &method.name,
                        &pname,
                        &arg.ty,
                        arg.required,
                        t,
                        profile,
                    )?;
                    match PARAM_TY_PINS
                        .iter()
                        .find(|(m, p, _)| *m == method.name && *p == pname)
                    {
                        Some((_, _, pin)) => {
                            consumed_param_ty_pins.insert((method.name.clone(), pname.clone()));
                            let pin = if profile.signed_game_score_chat_id
                                && method.name == "setGameScore"
                                && pname == "chat_id"
                            {
                                "ChatId"
                            } else if profile.signed_game_score
                                && method.name == "setGameScore"
                                && pname == "score"
                            {
                                "i32"
                            } else if let Some((_, _, wide_pin)) = WIDE_INVOICE_TIP_PINS
                                .iter()
                                .find(|(method_name, param, _)| {
                                    wide_invoice_tips
                                        && *method_name == method.name
                                        && *param == pname
                                })
                            {
                                *wide_pin
                            } else {
                                *pin
                            };
                            if t.to_string() != pin {
                                return Err(format!(
                                    "build_schema: {}.{}: param_ty override {t} != pinned {pin}",
                                    method.name, pname
                                ));
                            }
                        }
                        None => {
                            if profile.strict_pins {
                                return Err(format!(
                                    "build_schema: {}.{}: param_ty override has no pin entry (strict pins)",
                                    method.name, pname
                                ));
                            }
                        }
                    }
                    t.clone()
                }
                None if method.name == "sendMediaGroup" && pname == "media" => {
                    // This derived type supersedes the historical override pin
                    // for this one argument; the official type and requiredness
                    // are still checked above and in the derivation.
                    consumed_param_ty_pins.insert((method.name.clone(), pname.clone()));
                    derive_album_parameter(&arg.ty, arg.required)?
                }
                None => {
                    if let Some(bound) = RustArgumentRole::for_parameter(&pname)
                        .and_then(|role| role.bind(&arg.ty, arg.required))
                    {
                        let historical_pin = PARAM_TY_PINS
                            .iter()
                            .find(|(m, p, _)| *m == method.name && *p == pname);
                        if let Some((_, _, pin)) = historical_pin {
                            if bound.to_string() != *pin {
                                return Err(format!(
                                    "build_schema: {}.{}: derived Rust binding {bound} != pinned exception {pin}",
                                    method.name, pname
                                ));
                            }
                            consumed_param_ty_pins.insert((method.name.clone(), pname.clone()));
                        }
                        bound
                    } else {
                        let base = dom_base(
                            &arg.ty,
                            &format!("{}.{}", method.name, pname),
                            &mut fallbacks,
                        );
                        if arg.required {
                            base
                        } else {
                            Type::Option(Box::new(base))
                        }
                    }
                }
            };
            let descr = ov
                .sibling
                .as_ref()
                .and_then(|sib| sibling_descr.get(sib))
                .and_then(|m| m.get(&pname))
                .cloned()
                .unwrap_or_else(|| field_doc(arg, &doc_ctx));
            params.push(Param {
                name: pname,
                ty,
                descr,
            });
        }

        if let Some(dest) = dest_ov {
            for add in &dest.add {
                if params.iter().any(|p| p.name == add.name) {
                    return Err(format!(
                        "build_schema: {}.{}: destination add collides with an existing param (exact consumption)",
                        method.name, add.name
                    ));
                }
                match DEST_ADD_TY_PINS
                    .iter()
                    .find(|(m, p, _)| *m == method.name && *p == add.name)
                {
                    Some((_, _, pin)) => {
                        if add.ty.to_string() != *pin {
                            return Err(format!(
                                "build_schema: {}.{}: destination add ty {} != pinned {pin}",
                                method.name, add.name, add.ty
                            ));
                        }
                        consumed_dest.insert((method.name.clone(), add.name.clone()));
                    }
                    None => {
                        if profile.strict_pins {
                            return Err(format!(
                                "build_schema: {}.{}: destination add has no pin entry (strict pins)",
                                method.name, add.name
                            ));
                        }
                    }
                }
                params.push(add.clone());
            }
        }

        methods.push(Method {
            names: (
                method.name.clone(),
                to_pascal(&method.name),
                to_snake(&method.name),
            ),
            return_ty,
            doc: doc_from(&method.description, &method.links, &doc_ctx),
            tg_doc: ov
                .tg_doc
                .clone()
                .unwrap_or_else(|| method.docs_link.clone()),
            tg_category: ov.tg_category.clone().unwrap_or_default(),
            notes: Vec::new(),
            multipart: ov.multipart.clone(),
            validation: ov.validation.clone(),
            params,
            sibling: ov.sibling.clone(),
        });
    }

    // Handwritten-multipart allowlist drift: a listed method that
    // is present in the contract must still be flagged multipart
    // (flag flip true->false is otherwise silent, since the gate
    // above is one-directional). Absence is not checked here
    // (partial unit contracts); the pinned-fixture harness test
    // asserts all 11 entries exist and are multipart in the
    // pinned IR.
    for name in MULTIPART_NON_AUTODETECT_METHODS {
        let found = contract.methods.iter().find(|m| &m.name == name);
        if let Some(m) = found {
            if !m.multipart {
                return Err(format!(
                    "build_schema: {name} is a non-autodetect multipart method but contract flag is false (stale allowlist or IR flip)"
                ));
            }
        }
    }

    // Synthetic teloxide-only methods: verbatim profile data,
    // appended after all IR methods, keys in sorted order.
    {
        let contract_names: std::collections::BTreeSet<&str> =
            contract.methods.iter().map(|m| m.name.as_str()).collect();
        let contract_snakes: std::collections::BTreeSet<String> =
            contract.methods.iter().map(|m| to_snake(&m.name)).collect();
        let mut seen_synthetic: std::collections::BTreeSet<&str> =
            std::collections::BTreeSet::new();
        for spec in profile.synthetic_methods.values() {
            if spec.names.len() != 3 {
                return Err(format!(
                    "build_schema: synthetic method {:?} must have exactly 3 names",
                    spec.names
                ));
            }
            // Camel-to-camel and snake-to-snake collision checks
            // (comparing snake synthetic names against raw camel
            // contract names, as before, never fires).
            if contract_names.contains(spec.names[0].as_str())
                || contract_snakes.contains(&spec.names[2])
                || !seen_synthetic.insert(spec.names[0].as_str())
                || !seen_synthetic.insert(spec.names[2].as_str())
            {
                return Err(format!(
                    "build_schema: synthetic method {} collides with a contract/synthetic method",
                    spec.names[2]
                ));
            }
        }
    }
    for (name, spec) in &profile.synthetic_methods {
        if *name != spec.names[0] {
            return Err(format!(
                "build_schema: synthetic map key {name} != names[0] {}",
                spec.names[0]
            ));
        }
        if to_snake(&spec.names[0]) != spec.names[2] {
            return Err(format!(
                "build_schema: synthetic {} names[2] {} != snake(names[0])",
                spec.names[0], spec.names[2]
            ));
        }
        if profile.strict_pins {
            match SYNTHETIC_SIBLING_PINS
                .iter()
                .find(|(m, _)| *m == name.as_str())
            {
                Some((_, pin)) => {
                    if spec.sibling.as_deref() != Some(*pin).filter(|x| !x.is_empty())
                        && !(pin.is_empty() && spec.sibling.is_none())
                    {
                        return Err(format!(
                            "build_schema: synthetic {}.sibling {:?} != pinned {pin:?} (strict pins)",
                            spec.names[0], spec.sibling
                        ));
                    }
                }
                None => {
                    return Err(format!(
                        "build_schema: synthetic {} has no sibling pin entry (strict pins)",
                        spec.names[0]
                    ));
                }
            }
        }
        // Sibling shared-param types must agree with the main method;
        // a declared sibling that does not resolve is an Err.
        if let Some(sib_name) = &spec.sibling {
            let sib = methods
                .iter()
                .find(|m| &m.names.0 == sib_name)
                .ok_or_else(|| {
                    format!(
                        "build_schema: synthetic {} sibling {sib_name} not found",
                        spec.names[0]
                    )
                })?;
            for p in &spec.params {
                if let Some(sp) = sib.params.iter().find(|x| x.name == p.name) {
                    if sp.ty != p.ty {
                        return Err(format!(
                            "build_schema: synthetic {}.{} ty {} != sibling {} ty {} (semantic precondition)",
                            spec.names[0], p.name, p.ty, sib_name, sp.ty
                        ));
                    }
                }
            }
        }
        // Pin values enforced whenever a pin exists; missing pins
        // are Err only in strict mode.
        for p in &spec.params {
            match SYNTHETIC_TY_PINS
                .iter()
                .find(|(m, pp, _)| *m == name.as_str() && *pp == p.name)
            {
                Some((_, _, pin)) => {
                    let pin = if profile.signed_game_score
                        && name == "setGameScoreInline"
                        && p.name == "score"
                    {
                        "i32"
                    } else if profile.derive_inline_reply_markup
                        && p.name == "reply_markup"
                        && matches!(
                            name.as_str(),
                            "editMessageLiveLocationInline" | "stopMessageLiveLocationInline"
                        )
                    {
                        "Option<InlineKeyboardMarkup>"
                    } else {
                        *pin
                    };
                    if p.ty.to_string() != pin {
                        return Err(format!(
                            "build_schema: synthetic {}.{} ty {} != pinned {pin}",
                            spec.names[0], p.name, p.ty
                        ));
                    }
                    consumed_synthetic.insert((name.clone(), p.name.clone()));
                }
                None => {
                    if profile.strict_pins {
                        return Err(format!(
                            "build_schema: synthetic {}.{} has no pin entry (strict pins)",
                            spec.names[0], p.name
                        ));
                    }
                }
            }
        }
        match SYNTHETIC_TY_PINS
            .iter()
            .find(|(m, pp, _)| *m == name.as_str() && *pp == "<return>")
        {
            Some((_, _, pin)) => {
                if spec.return_ty.to_string() != *pin {
                    return Err(format!(
                        "build_schema: synthetic {}.<return> ty {} != pinned {pin}",
                        spec.names[0], spec.return_ty
                    ));
                }
                consumed_synthetic.insert((name.clone(), "<return>".to_string()));
            }
            None => {
                if profile.strict_pins {
                    return Err(format!(
                        "build_schema: synthetic {}.<return> has no pin entry (strict pins)",
                        spec.names[0]
                    ));
                }
            }
        }
        methods.push(Method {
            names: (
                spec.names[0].clone(),
                spec.names[1].clone(),
                spec.names[2].clone(),
            ),
            return_ty: spec.return_ty.clone(),
            doc: spec.doc.clone(),
            tg_doc: spec.tg_doc.clone(),
            tg_category: spec.tg_category.clone(),
            notes: Vec::new(),
            multipart: spec.multipart.clone(),
            validation: spec.validation.clone(),
            params: spec.params.clone(),
            sibling: spec.sibling.clone(),
        });
    }

    // Strict reverse pin consumption: every pin entry must have
    // been consumed (a deleted override/spec/add leaves a stale
    // pin, which is an Err in strict mode).
    if profile.strict_pins {
        for (m, p, _) in METHOD_PARAM_PINS {
            if !consumed_params.contains(&(m.to_string(), p.to_string())) {
                return Err(format!(
                    "build_schema: stale METHOD_PARAM_PINS entry {m}.{p} not consumed (strict pins)"
                ));
            }
        }
        for (m, _) in RETURN_PARAM_PINS {
            if !consumed_returns.contains(*m) {
                return Err(format!(
                    "build_schema: stale RETURN_PARAM_PINS entry {m} not consumed (strict pins)"
                ));
            }
        }
        for (m, p, _) in SYNTHETIC_TY_PINS {
            if !consumed_synthetic.contains(&(m.to_string(), p.to_string())) {
                return Err(format!(
                    "build_schema: stale SYNTHETIC_TY_PINS entry {m}.{p} not consumed (strict pins)"
                ));
            }
        }
        for (m, p, _) in PARAM_TY_PINS {
            if !consumed_param_ty_pins.contains(&(m.to_string(), p.to_string())) {
                return Err(format!(
                    "build_schema: stale PARAM_TY_PINS entry {m}.{p} not consumed (strict pins)"
                ));
            }
        }
        for (m, _) in RETURN_TY_PINS {
            if !consumed_return_ty_pins.contains(*m) {
                return Err(format!(
                    "build_schema: stale RETURN_TY_PINS entry {m} not consumed (strict pins)"
                ));
            }
        }
        for (m, p, _) in DEST_ADD_TY_PINS {
            if !consumed_dest.contains(&(m.to_string(), p.to_string())) {
                return Err(format!(
                    "build_schema: stale DEST_ADD_TY_PINS entry {m}.{p} not consumed (strict pins)"
                ));
            }
        }
    }

    let tg_categories: HashMap<String, String> = profile.tg_categories.clone();
    let api_version = ApiVersion {
        ver: profile.api_version.ver.clone(),
        date: profile.api_version.date.clone(),
    };
    Ok((
        Schema {
            api_version,
            methods,
            tg_categories,
        },
        fallbacks,
    ))
}

/// Pre-patch contract check for `patch_ty` targets: the hardcoded
/// patch table asserts schema types after lowering; validate the
/// *contract* kinds here so an IR mutation (e.g. Str -> Or) fails
/// as Err instead of slipping through patching or panicking.
fn validate_patch_targets(contract: &Contract, profile: &TeloxideProfile) -> Result<(), String> {
    // NOTE: entry lists must stay in sync with `patch_ty` below.
    // (snake method, param, group) — groups mirror patch_ty from-types.
    const PATCH_TARGETS: &[(&str, &str, &str)] = &[
        ("set_webhook", "url", "url_req"),
        ("answer_callback_query", "url", "url_opt"),
        ("send_invoice", "photo_url", "url_opt"),
        ("send_poll", "close_date", "date_u64"),
        ("ban_chat_member", "until_date", "date_u64"),
        ("kick_chat_member", "until_date", "date_u64"),
        ("restrict_chat_member", "until_date", "date_u64"),
        ("approve_suggested_post", "send_date", "date_u64"),
        ("create_chat_invite_link", "expire_date", "date_i64"),
        ("edit_chat_invite_link", "expire_date", "date_i64"),
        (
            "set_user_emoji_status",
            "emoji_status_expiration_date",
            "date_i64",
        ),
    ];
    for (mname, pname, group) in PATCH_TARGETS {
        let want_int = group.starts_with("date");
        let expect_required = *group == "url_req";
        if let Some(method) = contract
            .methods
            .iter()
            .find(|m| to_snake(&m.name) == *mname)
        {
            let arg = method
                .args
                .iter()
                .find(|a| a.name == *pname)
                .ok_or_else(|| format!("patch target {mname}.{pname} missing in contract"))?;
            let kind_ok = if want_int {
                matches!(arg.ty, Ty::Int { .. })
            } else {
                matches!(arg.ty, Ty::Str { .. })
            };
            if !kind_ok || arg.required != expect_required {
                return Err(format!(
                    "patch target {mname}.{pname}: contract type {:?} required={} is not the {} patch from-type (semantic precondition)",
                    arg.ty, arg.required, group
                ));
            }
        } else if let Some(spec) = profile
            .synthetic_methods
            .values()
            .find(|s| s.names[2] == *mname)
        {
            let param = spec
                .params
                .iter()
                .find(|a| a.name == *pname)
                .ok_or_else(|| {
                    format!("patch target {mname}.{pname} missing in synthetic profile")
                })?;
            let ok = match *group {
                "url_req" => matches!(param.ty, Type::String),
                "url_opt" => {
                    matches!(param.ty, Type::Option(ref inner) if matches!(**inner, Type::String))
                }
                "date_u64" => {
                    matches!(param.ty, Type::Option(ref inner) if matches!(**inner, Type::u64))
                }
                "date_i64" => {
                    matches!(param.ty, Type::Option(ref inner) if matches!(**inner, Type::i64))
                }
                _ => false,
            };
            if !ok {
                return Err(format!(
                    "patch target {mname}.{pname}: synthetic param type {} is not the {} from-type (semantic precondition)",
                    param.ty, group
                ));
            }
        } else {
            return Err(format!(
                "patch target method {mname} missing in contract and synthetic profile"
            ));
        }
    }
    Ok(())
}

/// Full teloxide pipeline: build then patch_schema then patch_ty,
/// mirroring `codegen::schema::get`.
pub fn get_schema(
    contract: &Contract,
    profile: &TeloxideProfile,
) -> Result<(Schema, Vec<String>), String> {
    validate_profile_patch_ty(profile)?;
    validate_patch_targets(contract, profile)?;
    let (schema, fallbacks) = build_schema(contract, profile)?;
    let schema = patch_schema(schema);
    let schema = patch_ty(schema);
    Ok((schema, fallbacks))
}

// ---------- patch.rs (ported verbatim) ----------

pub fn patch_schema(mut schema: Schema) -> Schema {
    fn check(l: &Option<&str>, r: &str) -> bool {
        l.map(|m| r == m).unwrap_or(true)
    }

    schema.methods.iter_mut().for_each(|method| {
        method
            .params
            .iter_mut()
            .map(|p| &mut p.name)
            .for_each(escape_kw);

        DOC_PATCHES.iter().for_each(|(key, patch)| match key {
            Target::Method(m) => {
                if check(m, &method.names.0) {
                    method.doc.patch(patch, *key);
                }
            }
            Target::Field {
                method_name: m,
                field_name: f,
            } => {
                if check(m, &method.names.0) {
                    method
                        .params
                        .iter_mut()
                        .filter(|p| check(f, &p.name))
                        .for_each(|p| p.descr.patch(patch, *key))
                }
            }
            Target::Any { method_name: m } => {
                if check(m, &method.names.0) {
                    method.doc.patch(patch, *key);

                    method
                        .params
                        .iter_mut()
                        .for_each(|p| p.descr.patch(patch, *key))
                }
            }
        });
    });

    schema
}

static DOC_PATCHES: &[(Target, Patch)] = &[
    (
        Target::Any { method_name: None },
        Patch::ReplaceLink {
            name: "More info on Sending Files »",
            value: "crate::types::InputFile",
        },
    ),
    (
        Target::Field {
            method_name: Some("sendChatAction"),
            field_name: Some("action"),
        },
        Patch::ReplaceLink {
            name: "text messages",
            value: "crate::payloads::SendMessage",
        },
    ),
    (
        Target::Field {
            method_name: Some("sendChatAction"),
            field_name: Some("action"),
        },
        Patch::ReplaceLink {
            name: "photos",
            value: "crate::payloads::SendPhoto",
        },
    ),
    (
        Target::Field {
            method_name: Some("sendChatAction"),
            field_name: Some("action"),
        },
        Patch::ReplaceLink {
            name: "videos",
            value: "crate::payloads::SendVideo",
        },
    ),
    (
        Target::Field {
            method_name: Some("sendChatAction"),
            field_name: Some("action"),
        },
        Patch::ReplaceLink {
            name: "voice notes",
            value: "crate::payloads::SendVoice",
        },
    ),
    (
        Target::Field {
            method_name: Some("sendChatAction"),
            field_name: Some("action"),
        },
        Patch::ReplaceLink {
            name: "general files",
            value: "crate::payloads::SendDocument",
        },
    ),
    (
        Target::Field {
            method_name: Some("sendChatAction"),
            field_name: Some("action"),
        },
        Patch::ReplaceLink {
            name: "location data",
            value: "crate::payloads::SendLocation",
        },
    ),
    (
        Target::Field {
            method_name: Some("sendChatAction"),
            field_name: Some("action"),
        },
        Patch::ReplaceLink {
            name: "video notes",
            value: "crate::payloads::SendVideoNote",
        },
    ),
    (
        Target::Field {
            method_name: Some("sendChatAction"),
            field_name: Some("action"),
        },
        Patch::ReplaceLink {
            name: "stickers",
            value: "crate::payloads::SendSticker",
        },
    ),
    (
        Target::Any { method_name: None },
        Patch::Custom(intra_links),
    ),
    (
        Target::Method(Some("addStickerToSet")),
        Patch::Replace {
            text: "You **must** use exactly one of the fields _png\\_sticker_ or _tgs\\_sticker_. ",
            with: "",
        },
    ),
    (
        Target::Method(Some("GetFile")),
        Patch::Replace {
            text: "The file can then be downloaded via the link `https://api.telegram.org/file/bot<token>/<file_path>`, where `<file_path>` is taken from the response. It is guaranteed that the link will be valid for at least 1 hour. When the link expires, a new one can be requested by calling [`GetFile`] again.",
            with: "The file can then be downloaded via the method [`Bot::download_file(file_path, dst)`], where `file_path` is taken from the response. It is guaranteed that the path from [`GetFile`] will be valid for at least 1 hour. When the path expires, a new one can be requested by calling [`GetFile`].",
        },
    ),
    (
        Target::Method(Some("GetFile")),
        Patch::AddLink {
            name: "`Bot::download_file(file_path, dst)`",
            value: "crate::net::Download::download_file",
        },
    ),
];

#[derive(Debug, Clone, Copy)]
enum Target<'a> {
    Any {
        method_name: Option<&'a str>,
    },
    Method(Option<&'a str>),
    Field {
        method_name: Option<&'a str>,
        field_name: Option<&'a str>,
    },
}

impl Target<'_> {
    fn is_exact(&self) -> bool {
        match self {
            Target::Method(m) => m.is_some(),
            Target::Field {
                method_name,
                field_name,
            } => method_name.is_some() && field_name.is_some(),
            Target::Any { method_name: _ } => false,
        }
    }
}

enum Patch<'a> {
    ReplaceLink { name: &'a str, value: &'a str },
    AddLink { name: &'a str, value: &'a str },
    Replace { text: &'a str, with: &'a str },
    Custom(fn(&mut Doc)),
}

impl Doc {
    fn patch(&mut self, patch: &Patch, key: Target) {
        match patch {
            Patch::ReplaceLink { name, value } => {
                if let Some(link) = self.md_links.get_mut(*name) {
                    link.clear();
                    *link += *value;
                } else if key.is_exact() {
                    panic!("Patch error: {key:?} doesn't have link {name}");
                }
            }
            Patch::AddLink { name, value } => {
                self.md_links
                    .insert((*name).to_owned(), (*value).to_owned());
            }
            Patch::Replace { text, with } => self.md = self.md.replace(*text, with),
            Patch::Custom(f) => f(self),
        }
    }
}

fn intra_links(doc: &mut Doc) {
    let mut repls_t = Vec::new();
    let mut repls_m = Vec::new();

    doc.md_links
        .iter_mut()
        .filter(|(k, v)| {
            v.starts_with("https://core.telegram.org/bots/api#")
                && !k.contains(&['-', '_', '.', ' '][..])
        })
        .for_each(|(k, v)| {
            if let Some(c) = k.chars().next() {
                match () {
                    _ if k == "games" => {}
                    _ if k == "unbanned" => *v = String::from("crate::payloads::UnbanChatMember"),
                    _ if c.is_lowercase() && !["update"].contains(&&**k) => {
                        repls_m.push(k.clone());
                        *v = format!("crate::payloads::{}", to_uppercase(k));
                    }
                    _ => {
                        repls_t.push(k.clone());
                        *v = format!("crate::types::{k}");
                    }
                }
            }
        });

    for repl in repls_t {
        if let Some(value) = doc.md_links.swap_remove(repl.as_str()) {
            doc.md = doc
                .md
                .replace(format!("[{repl}]").as_str(), &format!("[`{repl}`]"));
            doc.md_links.insert(format!("`{repl}`"), value);
        }
    }

    for repl in repls_m {
        if let Some(value) = doc.md_links.swap_remove(repl.as_str()) {
            let repln = to_uppercase(&repl);
            doc.md = doc
                .md
                .replace(format!("[{repl}]").as_str(), &format!("[`{repln}`]"));
            doc.md_links.insert(format!("`{repln}`"), value);
        }
    }
}

pub(crate) fn escape_kw(s: &mut String) {
    if ["type"].contains(&s.as_str()) {
        *s = format!("{s}_");
    }
}

pub fn patch_ty(mut schema: Schema) -> Schema {
    patch_types(
        &mut schema,
        Type::String,
        Type::Url,
        &[("set_webhook", "url")],
    );

    patch_types(
        &mut schema,
        Type::Option(Box::new(Type::String)),
        Type::Option(Box::new(Type::Url)),
        &[
            ("answer_callback_query", "url"),
            ("send_invoice", "photo_url"),
        ],
    );

    patch_types(
        &mut schema,
        Type::Option(Box::new(Type::u64)),
        Type::Option(Box::new(Type::DateTime)),
        &[
            ("send_poll", "close_date"),
            ("ban_chat_member", "until_date"),
            ("kick_chat_member", "until_date"),
            ("restrict_chat_member", "until_date"),
            ("approve_suggested_post", "send_date"),
        ],
    );
    patch_types(
        &mut schema,
        Type::Option(Box::new(Type::i64)),
        Type::Option(Box::new(Type::DateTime)),
        &[
            ("create_chat_invite_link", "expire_date"),
            ("edit_chat_invite_link", "expire_date"),
            ("set_user_emoji_status", "emoji_status_expiration_date"),
        ],
    );

    schema
}

fn patch_types(schema: &mut Schema, from: Type, to: Type, list: &[(&str, &str)]) {
    for &(method, param) in list {
        let m = schema
            .methods
            .iter_mut()
            .find(|m| m.names.2 == method)
            .expect("Couldn't find method for patching");

        let p = m
            .params
            .iter_mut()
            .find(|p| p.name == param)
            .expect("Couldn't find parameter for patching");

        assert_eq!(p.ty, from, "{method}::{param}");
        p.ty = to.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{DocumentedIr, resolve};

    fn contract_from(json: &str) -> Contract {
        let doc: DocumentedIr = serde_json::from_str(json).expect("fixture");
        resolve(&doc).expect("resolve")
    }

    #[test]
    fn dom_base_mapping_and_or_fallback_diagnostic() {
        let c = contract_from(
            r#"{"version":"","methods":[{"name":"doThing","return_type":{"kind":"bool","const":true},"args":[
              {"name":"opaque_target","required":true,"type":{"kind":"or","items":[{"kind":"integer"},{"kind":"string"}]}},
              {"name":"note","required":false,"type":{"kind":"string"}}
            ]}],"objects":[]}"#,
        );
        let profile = TeloxideProfile::default();
        let (schema, fallbacks) = build_schema(&c, &profile).expect("build");
        let m = &schema.methods[0];
        assert_eq!(
            m.names,
            (
                "doThing".to_string(),
                "DoThing".to_string(),
                "do_thing".to_string()
            )
        );
        assert_eq!(m.return_ty, Type::True);
        assert_eq!(
            m.params[0].ty,
            Type::i64,
            "or lowers to first alternative (teloxide compat)"
        );
        assert_eq!(m.params[1].ty, Type::Option(Box::new(Type::String)));
        assert!(
            fallbacks
                .iter()
                .any(|d| d.contains("doThing.opaque_target") && d.contains("first alternative")),
            "{fallbacks:?}"
        );
    }

    #[test]
    fn profile_param_ty_and_synthetic_methods_apply() {
        let c = contract_from(
            r#"{"version":"10.5","methods":[{"name":"getThing","return_type":{"kind":"integer"},"args":[
              {"name":"chat_id","required":true,"type":{"kind":"integer"}},
              {"name":"inline_message_id","required":false,"type":{"kind":"string"}}
            ]}],"objects":[]}"#,
        );
        let profile: TeloxideProfile = serde_json::from_str(
            r#"{
              "api_version": {"ver":"10.5","date":"November 22, 2026"},
              "methods": {"getThing": {"param_ty": {"chat_id": {"RawTy":"ChatId"}}, "sibling": "getThingInline", "tg_category": "test-cat"}},
              "synthetic_methods": {"getThingInline": {
                "names": ["getThingInline","GetThingInline","get_thing_inline"],
                "return_ty": "True",
                "doc": {"md":"inline doc","md_links":{}},
                "params": [{"name":"inline_message_id","ty":"String","descr":{"md":"id doc","md_links":{}}}]
              }},
              "tg_categories": {"test-cat": "Test"}
            }"#,
        )
        .expect("profile parses");
        let (schema, _) = build_schema(&c, &profile).expect("schema");
        assert_eq!(schema.api_version.ver, "10.5");
        assert_eq!(schema.methods.len(), 2);
        let m = &schema.methods[0];
        assert_eq!(
            m.params.len(),
            1,
            "inline_message_id dropped for sibling method"
        );
        assert_eq!(m.params[0].ty, Type::RawTy("ChatId".to_string()));
        assert_eq!(m.tg_category, "test-cat");
        let syn = &schema.methods[1];
        assert_eq!(syn.names.1, "GetThingInline");
        assert_eq!(syn.return_ty, Type::True);
        assert_eq!(syn.params[0].descr.md, "id doc");
    }

    #[test]
    fn patch_ty_rewrites_dates_and_urls() {
        // patch_ty expects the full production method set (it panics
        // on missing methods, by teloxide design); build that set
        // directly and assert every rewrite lands.
        fn method(snake: &str, param: &str, ty: Type) -> Method {
            Method {
                names: (snake.to_string(), snake.to_string(), snake.to_string()),
                return_ty: Type::bool,
                doc: Doc {
                    md: String::new(),
                    md_links: HashMap::default(),
                },
                tg_doc: String::new(),
                tg_category: String::new(),
                notes: Vec::new(),
                multipart: Vec::new(),
                validation: None,
                params: vec![Param {
                    name: param.to_string(),
                    ty,
                    descr: Doc {
                        md: String::new(),
                        md_links: HashMap::default(),
                    },
                }],
                sibling: None,
            }
        }
        let opt = |t: Type| Type::Option(Box::new(t));
        let schema = Schema {
            api_version: ApiVersion {
                ver: "10.5".into(),
                date: String::new(),
            },
            tg_categories: HashMap::default(),
            methods: vec![
                method("set_webhook", "url", Type::String),
                method("answer_callback_query", "url", opt(Type::String)),
                method("send_invoice", "photo_url", opt(Type::String)),
                method("send_poll", "close_date", opt(Type::u64)),
                method("ban_chat_member", "until_date", opt(Type::u64)),
                method("kick_chat_member", "until_date", opt(Type::u64)),
                method("restrict_chat_member", "until_date", opt(Type::u64)),
                method("approve_suggested_post", "send_date", opt(Type::u64)),
                method("create_chat_invite_link", "expire_date", opt(Type::i64)),
                method("edit_chat_invite_link", "expire_date", opt(Type::i64)),
                method(
                    "set_user_emoji_status",
                    "emoji_status_expiration_date",
                    opt(Type::i64),
                ),
            ],
        };
        let schema = patch_ty(schema);
        let ty_of = |snake: &str| {
            schema
                .methods
                .iter()
                .find(|m| m.names.2 == snake)
                .unwrap()
                .params[0]
                .ty
                .clone()
        };
        assert_eq!(ty_of("set_webhook"), Type::Url);
        assert_eq!(ty_of("answer_callback_query"), opt(Type::Url));
        assert_eq!(ty_of("send_invoice"), opt(Type::Url));
        for m in [
            "send_poll",
            "ban_chat_member",
            "kick_chat_member",
            "restrict_chat_member",
            "approve_suggested_post",
            "create_chat_invite_link",
            "edit_chat_invite_link",
            "set_user_emoji_status",
        ] {
            assert_eq!(ty_of(m), opt(Type::DateTime), "{m}");
        }
    }

    fn fld(name: &str, ty: Ty, required: bool) -> Field {
        Field {
            name: name.to_string(),
            ty,
            required,
            description: String::new(),
            description_md: String::new(),
            links: Vec::new(),
            rules: Vec::new(),
        }
    }

    fn override_contract(arg_type_json: &str, required: bool, return_type_json: &str) -> Contract {
        let s = format!(
            r#"{{"version":"","methods":[{{"name":"getThing","return_type":{return_type_json},"args":[{{"name":"chat_id","required":{required},"type":{arg_type_json}}}]}}],"objects":[]}}"#
        );
        contract_from(&s)
    }

    fn override_profile(methods_json: &str, extra_json: &str) -> TeloxideProfile {
        let s = format!(
            r#"{{"api_version":{{"ver":"","date":""}},"methods":{methods_json}{extra_json}}}"#
        );
        serde_json::from_str(&s).expect("profile parses")
    }

    /// P0-4 semantic preconditions: an unchanged profile override
    /// must fail when the contract Ty it replaces mutates.
    #[test]
    fn typed_argument_roles_preserve_shape_and_requiredness() {
        let text = Ty::Str {
            default: None,
            one_of: vec![],
            const_value: None,
            min_len: None,
            max_len: None,
        };
        let integer = Ty::Int {
            default: None,
            literals: vec![],
            min: None,
            max: None,
        };
        let render = |name, ty: &Ty, required| {
            RustArgumentRole::for_parameter(name)
                .and_then(|role| role.bind(ty, required))
                .map(|t| t.to_string())
        };
        assert_eq!(
            render("business_connection_id", &text, false).as_deref(),
            Some("Option<BusinessConnectionId>")
        );
        assert_eq!(
            render("business_connection_id", &text, true).as_deref(),
            Some("BusinessConnectionId")
        );
        assert_eq!(
            render("message_effect_id", &text, false).as_deref(),
            Some("Option<EffectId>")
        );
        assert_eq!(
            render("explanation_parse_mode", &text, false).as_deref(),
            Some("Option<ParseMode>")
        );
        assert_eq!(render("explanation_parse_mode", &integer, false), None);
        assert_eq!(render("example_parse_mode", &text, false), None);
        assert_eq!(render("chat_id", &integer, true), None);
        assert_eq!(
            render("chat_id", &Ty::Or(vec![text, integer]), true).as_deref(),
            Some("Recipient")
        );
    }

    #[test]
    fn derives_album_type_only_from_the_exact_required_contract() {
        let members = ALBUM_MEDIA_TYPES;
        let array_of = |members: Vec<&str>| {
            Ty::Array(Box::new(Ty::Or(
                members
                    .into_iter()
                    .map(|name| Ty::Ref(name.to_owned()))
                    .collect(),
            )))
        };
        let narrow = Type::ArrayOf(Box::new(Type::RawTy("InputMediaGroupItem".into())));
        assert_eq!(
            derive_album_parameter(&array_of(members.to_vec()), true)
                .unwrap()
                .to_string(),
            narrow.to_string()
        );
        assert!(derive_album_parameter(&array_of(members.to_vec()), false).is_err());
        let mut reversed = members.to_vec();
        reversed.reverse();
        assert_eq!(
            derive_album_parameter(&array_of(reversed), true)
                .unwrap()
                .to_string(),
            narrow.to_string()
        );
        assert!(derive_album_parameter(&array_of(members[..4].to_vec()), true).is_err());
        let mut broadened = members.to_vec();
        broadened.push("InputMediaAnimation");
        assert!(derive_album_parameter(&array_of(broadened), true).is_err());
        let mut replaced = members.to_vec();
        replaced[4] = "InputMediaAnimation";
        assert!(derive_album_parameter(&array_of(replaced), true).is_err());
        let mut duplicate = members.to_vec();
        duplicate[4] = duplicate[0];
        assert!(derive_album_parameter(&array_of(duplicate), true).is_err());
    }

    #[test]
    fn param_override_precondition_mutations() {
        let int_ty = r#"{"kind":"integer"}"#;
        let str_ty = r#"{"kind":"string"}"#;
        let or_ty = r#"{"kind":"or","items":[{"kind":"integer"},{"kind":"string"}]}"#;
        let chat_id_prof = override_profile(
            r#"{"getThing":{"param_ty":{"chat_id":{"RawTy":"ChatId"}}}}"#,
            "",
        );
        // (a) int + ChatId: compatible
        assert!(build_schema(&override_contract(int_ty, true, int_ty), &chat_id_prof).is_ok());
        // (b) IR mutation int -> string under same override: Err
        assert!(build_schema(&override_contract(str_ty, true, int_ty), &chat_id_prof).is_err());
        // (c) Recipient on plain int: Err (Recipient is Or[int,str]-only)
        let recip_prof = override_profile(
            r#"{"getThing":{"param_ty":{"chat_id":{"RawTy":"Recipient"}}}}"#,
            "",
        );
        assert!(build_schema(&override_contract(int_ty, true, int_ty), &recip_prof).is_err());
        // (d) Recipient on Or[int,str]: Ok
        assert!(build_schema(&override_contract(or_ty, true, int_ty), &recip_prof).is_ok());
        // (e) Option wrapping must match requiredness
        let bare_u32 = override_profile(r#"{"getThing":{"param_ty":{"chat_id":"u32"}}}"#, "");
        assert!(build_schema(&override_contract(int_ty, false, int_ty), &bare_u32).is_err());
        let opt_u32 = override_profile(
            r#"{"getThing":{"param_ty":{"chat_id":{"Option":"u32"}}}}"#,
            "",
        );
        assert!(build_schema(&override_contract(int_ty, false, int_ty), &opt_u32).is_ok());
        // (f) return_ty precondition
        let bad_ret = override_profile(r#"{"getThing":{"return_ty":"String"}}"#, "");
        assert!(build_schema(&override_contract(int_ty, true, int_ty), &bad_ret).is_err());
        let ok_ret = override_profile(r#"{"getThing":{"return_ty":"u32"}}"#, "");
        assert!(build_schema(&override_contract(int_ty, true, int_ty), &ok_ret).is_ok());
        // (g) pinned value mismatch: sendChatAction.action pin is ChatAction
        let pin_contract = contract_from(
            r#"{"version":"","methods":[{"name":"sendChatAction","return_type":{"kind":"bool"},"args":[{"name":"action","required":true,"type":{"kind":"string","one_of":["typing","upload_photo","record_video","upload_video","record_voice","upload_voice","upload_document","choose_sticker","find_location","record_video_note","upload_video_note"]}}]}],"objects":[]}"#,
        );
        let wrong_pin =
            override_profile(r#"{"sendChatAction":{"param_ty":{"action":"String"}}}"#, "");
        assert!(build_schema(&pin_contract, &wrong_pin).is_err());
        let right_pin = override_profile(
            r#"{"sendChatAction":{"param_ty":{"action":{"RawTy":"ChatAction"}}}}"#,
            "",
        );
        assert!(build_schema(&pin_contract, &right_pin).is_ok());
        // (h) destination add colliding with a kept param: Err
        let dest_prof = override_profile(
            r#"{"getThing":{}}"#,
            r#","destination_overrides":{"getThing":{"drop":[],"add":[{"name":"chat_id","ty":"u32","descr":{"md":"","md_links":{}}}]}}"#,
        );
        assert!(build_schema(&override_contract(int_ty, true, int_ty), &dest_prof).is_err());
    }

    #[test]
    fn game_score_chat_id_pin_is_explicit_and_backward_compatible() {
        mod reviewed {
            include!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/support/reviewed_semantic_contract.rs"
            ));
        }
        let text = reviewed::reviewed_semantic_contract(&fixture_text("teloxide/bot_api_ir.json"));
        let doc = crate::contract::parse_teloxide_ir(&text).expect("parse reviewed fixture IR");
        let c = crate::contract::resolve(&doc).expect("resolve reviewed fixture contract");
        let mut p = parse_profile(&fixture_text("teloxide/schema_overrides.json")).unwrap();
        p.strict_pins = true;
        assert!(build_schema(&c, &p).is_ok());
        p.signed_game_score_chat_id = true;
        assert!(build_schema(&c, &p).unwrap_err().contains("pinned ChatId"));
        let overrides = &mut p.methods.get_mut("setGameScore").unwrap().param_ty;
        overrides.insert(
            "chat_id".to_string(),
            serde_json::from_str(r#"{"RawTy":"ChatId"}"#).unwrap(),
        );
        assert!(build_schema(&c, &p).is_ok());
        p.signed_game_score_chat_id = false;
        assert!(build_schema(&c, &p).unwrap_err().contains("pinned u32"));
    }

    /// Exact-set Or semantics, facet pins, strict pin existence,
    /// synthetic/dest pins — driven from the pinned fixture.
    #[test]
    fn override_precondition_fixture_mutations() {
        fn strict_pinned_profile() -> TeloxideProfile {
            let mut p = parse_profile(&fixture_text("teloxide/schema_overrides.json"))
                .expect("pinned profile parses");
            p.strict_pins = true;
            p
        }
        fn mutate_arg(c: &mut Contract, method: &str, arg: &str, ty: Ty) {
            for m in &mut c.methods {
                if m.name == method {
                    for a in &mut m.args {
                        if a.name == arg {
                            a.ty = ty;
                            return;
                        }
                    }
                }
            }
            panic!("mutation target {method}.{arg} not found");
        }
        // Unsupported contract kind under an override: Err.
        {
            let mut c = fixture_contract();
            mutate_arg(
                &mut c,
                "sendPhoto",
                "photo",
                Ty::Unsupported("bogus".to_string()),
            );
            assert!(build_schema(&c, &strict_pinned_profile()).is_err());
        }
        // Recipient exact-set: Or[Int,Str] -> Or[Int,Str,Bool] is Err.
        {
            let mut c = fixture_contract();
            mutate_arg(
                &mut c,
                "sendMessage",
                "chat_id",
                Ty::Or(vec![
                    plain_int_ty(),
                    plain_str_ty(),
                    Ty::Bool {
                        const_value: None,
                        default: None,
                    },
                ]),
            );
            assert!(build_schema(&c, &strict_pinned_profile()).is_err());
        }
        // Conditional-bare requiredness flip: editMessageText.text optional -> required.
        {
            let mut c = fixture_contract();
            for m in &mut c.methods {
                if m.name == "editMessageText" {
                    for a in &mut m.args {
                        if a.name == "text" {
                            a.required = true;
                        }
                    }
                }
            }
            assert!(build_schema(&c, &strict_pinned_profile()).is_err());
        }
        // Facet mutation: getUpdates.limit max 100 -> 100000.
        {
            let mut c = fixture_contract();
            mutate_arg(
                &mut c,
                "getUpdates",
                "limit",
                Ty::Int {
                    default: Some(100),
                    literals: vec![],
                    min: Some(1),
                    max: Some(100000),
                },
            );
            assert!(build_schema(&c, &strict_pinned_profile()).is_err());
        }
        // Facet deletion: getUpdates.limit facets removed entirely.
        {
            let mut c = fixture_contract();
            mutate_arg(&mut c, "getUpdates", "limit", plain_int_ty());
            assert!(build_schema(&c, &strict_pinned_profile()).is_err());
        }
        // Or-nested facets: sendMessage.chat_id Or[Int,Str] gains facets.
        {
            let mut c = fixture_contract();
            mutate_arg(
                &mut c,
                "sendMessage",
                "chat_id",
                Ty::Or(vec![
                    Ty::Int {
                        default: Some(42),
                        literals: vec![42],
                        min: None,
                        max: None,
                    },
                    Ty::Str {
                        one_of: vec!["x".to_string()],
                        const_value: None,
                        default: None,
                        min_len: Some(1),
                        max_len: None,
                    },
                ]),
            );
            assert!(build_schema(&c, &strict_pinned_profile()).is_err());
        }
        // Patch target requiredness flip: setWebhook.url required -> optional.
        {
            let mut c = fixture_contract();
            for m in &mut c.methods {
                if m.name == "setWebhook" {
                    for a in &mut m.args {
                        if a.name == "url" {
                            a.required = false;
                        }
                    }
                }
            }
            assert!(get_schema(&c, &strict_pinned_profile()).is_err());
        }
        // Synthetic ty mutation under strict pins.
        {
            let c = fixture_contract();
            let mut p = strict_pinned_profile();
            let spec = p
                .synthetic_methods
                .get_mut("editMessageCaptionInline")
                .expect("synthetic exists");
            spec.params[0].ty = Type::u32;
            assert!(build_schema(&c, &p).is_err());
        }
        // Destination-add ty mutation under strict pins.
        {
            let c = fixture_contract();
            let mut p = strict_pinned_profile();
            let dest = p
                .destination_overrides
                .get_mut("getGameHighScores")
                .expect("dest override exists");
            dest.add[0].ty = Type::String;
            assert!(build_schema(&c, &p).is_err());
        }
    }

    #[test]
    fn pin_field_kinds_detects_ir_mutations() {
        let fields = vec![
            fld(
                "id",
                Ty::Int {
                    default: None,
                    literals: vec![],
                    min: None,
                    max: None,
                },
                true,
            ),
            fld("owner", Ty::Ref("User".into()), false),
            fld(
                "flag",
                Ty::Bool {
                    const_value: None,
                    default: None,
                },
                false,
            ),
        ];
        let spec: &[(&str, &str, bool)] = &[
            ("id", "int", true),
            ("owner", "ref:User", false),
            ("flag", "bool:plain", false),
        ];
        assert!(pin_field_kinds("T", &fields, spec).is_ok());
        // kind flip
        let mut m = fields.clone();
        m[0].ty = Ty::Str {
            one_of: vec![],
            const_value: None,
            default: None,
            min_len: None,
            max_len: None,
        };
        assert!(pin_field_kinds("T", &m, spec).is_err());
        // required flip
        let mut m = fields.clone();
        m[1].required = true;
        assert!(pin_field_kinds("T", &m, spec).is_err());
        // ref retarget
        let mut m = fields.clone();
        m[1].ty = Ty::Ref("Chat".into());
        assert!(pin_field_kinds("T", &m, spec).is_err());
        // const gain on a plain bool: kind mismatch (bool:plain)
        let mut m = fields.clone();
        m[2].ty = Ty::Bool {
            const_value: Some(true),
            default: None,
        };
        assert!(pin_field_kinds("T", &m, spec).is_err());
        // facet addition on a plain int field: unpinned facet Err
        let mut m = fields.clone();
        m[0].ty = Ty::Int {
            default: None,
            literals: vec![],
            min: None,
            max: Some(10),
        };
        assert!(pin_field_kinds("T", &m, spec).is_err());
        // field added / removed (exact-set)
        let mut m = fields.clone();
        m.push(fld(
            "extra",
            Ty::Int {
                default: None,
                literals: vec![],
                min: None,
                max: None,
            },
            false,
        ));
        assert!(pin_field_kinds("T", &m, spec).is_err());
        // one_of mutation via pin_string_one_of
        let tags = vec![fld(
            "type",
            Ty::Str {
                one_of: vec!["a".into(), "b".into()],
                const_value: None,
                default: None,
                min_len: None,
                max_len: None,
            },
            true,
        )];
        assert!(pin_string_one_of("T", &tags, "type", &["b", "a"]).is_ok());
        assert!(pin_string_one_of("T", &tags, "type", &["a"]).is_err());
        // bounds appearing where unbounded pinned
        let bounded = vec![fld(
            "n",
            Ty::Int {
                default: None,
                literals: vec![],
                min: Some(0),
                max: Some(10),
            },
            true,
        )];
        assert!(pin_unbounded("T", &bounded, &["n"]).is_err());
        assert!(pin_unbounded("T", &fields, &["id"]).is_ok());
    }

    #[test]
    fn exact_documented_object_ranges_only_relax_the_named_historical_precondition() {
        let field = |max| {
            fld(
                "size",
                Ty::Int {
                    default: None,
                    literals: vec![],
                    min: Some(1),
                    max: Some(max),
                },
                true,
            )
        };
        let same_bound_other_surface = [field(6)];
        assert!(check_object_facets("RichBlockSectionHeading", &same_bound_other_surface).is_ok());
        assert!(check_object_facets("RichBlockSectionHeading", &[field(7)]).is_err());
        assert!(check_object_facets("UnreviewedObject", &same_bound_other_surface).is_err());
    }

    fn fixture_contract() -> Contract {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/teloxide/bot_api_ir.json");
        let text = std::fs::read_to_string(&path).expect("fixture IR");
        let doc = crate::contract::parse_teloxide_ir(&text).expect("parse teloxide IR");
        crate::contract::resolve(&doc).expect("resolve fixture contract")
    }

    fn fixture_text(rel: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(rel);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
    }

    fn mutate_field_ty(c: &mut Contract, obj: &str, field: &str, ty: Ty) {
        for o in &mut c.objects {
            if o.name == obj {
                if let ObjectKind::Struct(fs) = &mut o.kind {
                    for f in fs.iter_mut() {
                        if f.name == field {
                            f.ty = ty;
                            return;
                        }
                    }
                }
            }
        }
        panic!("mutation target {obj}.{field} not found");
    }

    fn plain_str_ty() -> Ty {
        Ty::Str {
            one_of: vec![],
            const_value: None,
            default: None,
            min_len: None,
            max_len: None,
        }
    }

    fn plain_int_ty() -> Ty {
        Ty::Int {
            default: None,
            literals: vec![],
            min: None,
            max: None,
        }
    }

    /// Permanent mutation regressions: flipping one member field's
    /// contract kind in each previously name-only module must make
    /// generation fail (validate runs before any rustfmt use).
    #[test]
    fn member_kind_mutations_detected_per_module() {
        let toml = std::path::Path::new("rustfmt.toml");
        // rich: RichTextBold.text Ref -> Str
        {
            let mut c = fixture_contract();
            mutate_field_ty(&mut c, "RichTextBold", "text", plain_str_ty());
            let prof = super::rich::parse_rich_profile(&fixture_text("teloxide-rich-profile.json"))
                .expect("rich profile");
            assert!(
                super::rich::generate_rich_file(&c, &prof, "rustfmt", toml).is_err(),
                "rich member kind mutation must be detected"
            );
        }
        // input_media: InputMediaPhoto.media Str -> Int
        {
            let mut c = fixture_contract();
            mutate_field_ty(&mut c, "InputMediaPhoto", "media", plain_int_ty());
            let prof = super::input_media::parse_input_media_profile(&fixture_text(
                "teloxide-input-media-profile.json",
            ))
            .expect("input media profile");
            assert!(
                super::input_media::generate_input_media_file(&c, &prof, "rustfmt", toml).is_err(),
                "input_media member kind mutation must be detected"
            );
        }
        // input_media caption bound: 1024 -> 512
        {
            let mut c = fixture_contract();
            mutate_field_ty(
                &mut c,
                "InputMediaPhoto",
                "caption",
                Ty::Str {
                    one_of: vec![],
                    const_value: None,
                    default: None,
                    min_len: Some(0),
                    max_len: Some(512),
                },
            );
            let prof = super::input_media::parse_input_media_profile(&fixture_text(
                "teloxide-input-media-profile.json",
            ))
            .expect("input media profile");
            assert!(
                super::input_media::generate_input_media_file(&c, &prof, "rustfmt", toml).is_err(),
                "caption bound mutation must be detected"
            );
        }
        // input_rich: InputRichBlockParagraph.text Ref -> Str
        {
            let mut c = fixture_contract();
            mutate_field_ty(&mut c, "InputRichBlockParagraph", "text", plain_str_ty());
            let prof = super::input_rich::parse_input_rich_profile(&fixture_text(
                "teloxide-input-rich-profile.json",
            ))
            .expect("input rich profile");
            assert!(
                super::input_rich::generate_input_rich_file(&c, &prof, "rustfmt", toml).is_err(),
                "input_rich member kind mutation must be detected"
            );
        }
        // passport: PassportElementErrorDataField.data_hash Str -> Int
        {
            let mut c = fixture_contract();
            mutate_field_ty(
                &mut c,
                "PassportElementErrorDataField",
                "data_hash",
                plain_int_ty(),
            );
            let prof = super::passport::parse_passport_profile(&fixture_text(
                "teloxide-passport-profile.json",
            ))
            .expect("passport profile");
            assert!(
                super::passport::generate_passport_file(&c, &prof, "rustfmt", toml).is_err(),
                "passport member kind mutation must be detected"
            );
        }
        // transaction: TransactionPartnerChat.chat Ref -> Int
        {
            let mut c = fixture_contract();
            mutate_field_ty(&mut c, "TransactionPartnerChat", "chat", plain_int_ty());
            let prof = super::transaction::parse_transaction_profile(&fixture_text(
                "teloxide-transaction-profile.json",
            ))
            .expect("transaction profile");
            assert!(
                super::transaction::generate_transaction_file(&c, &prof, "rustfmt", toml).is_err(),
                "transaction member kind mutation must be detected"
            );
        }
        // objects: Animation.duration Int -> Str
        {
            let mut c = fixture_contract();
            mutate_field_ty(&mut c, "Animation", "duration", plain_str_ty());
            let prof =
                super::objects::parse_object_profile(&fixture_text("teloxide-object-profile.json"))
                    .expect("object profile");
            assert!(
                super::objects::generate_member_file(&c, &prof, "Animation", "rustfmt", toml)
                    .is_err(),
                "objects member kind mutation must be detected"
            );
            // struct_block path (not masked by generate_member_file pin):
            // same mutation through generate_member_struct_block.
            assert!(
                super::objects::generate_member_struct_block(&c, &prof, "Animation").is_err(),
                "objects struct_block kind mutation must be detected"
            );
        }
        // rich macro types: RichBlockParagraph.text Ref -> Str
        {
            let mut c = fixture_contract();
            mutate_field_ty(&mut c, "RichBlockParagraph", "text", plain_str_ty());
            let prof = super::rich::parse_rich_profile(&fixture_text("teloxide-rich-profile.json"))
                .expect("rich profile");
            assert!(
                super::rich::generate_rich_file(&c, &prof, "rustfmt", toml).is_err(),
                "rich macro-type member kind mutation must be detected"
            );
        }
        // input_rich content wrapper: rich_message Ref -> Str
        {
            let mut c = fixture_contract();
            mutate_field_ty(
                &mut c,
                "InputRichMessageContent",
                "rich_message",
                plain_str_ty(),
            );
            let prof = super::input_rich::parse_input_rich_profile(&fixture_text(
                "teloxide-input-rich-profile.json",
            ))
            .expect("input rich profile");
            assert!(
                super::input_rich::generate_input_rich_file(&c, &prof, "rustfmt", toml).is_err(),
                "InputRichMessageContent mutation must be detected"
            );
        }
        // objects caption bound: InlineQueryResultPhoto.caption 1024 -> 512
        {
            let mut c = fixture_contract();
            mutate_field_ty(
                &mut c,
                "InlineQueryResultPhoto",
                "caption",
                Ty::Str {
                    one_of: vec![],
                    const_value: None,
                    default: None,
                    min_len: Some(0),
                    max_len: Some(512),
                },
            );
            let prof =
                super::objects::parse_object_profile(&fixture_text("teloxide-object-profile.json"))
                    .expect("object profile");
            assert!(
                super::objects::generate_member_file(
                    &c,
                    &prof,
                    "InlineQueryResultPhoto",
                    "rustfmt",
                    toml
                )
                .is_err(),
                "objects caption bound mutation must be detected"
            );
        }
    }

    #[test]
    fn multipart_gate_and_handwritten_allowlist_mutations() {
        // sendPoll: non-autodetect multipart method, nested Vec carrier.
        let ok_json = r#"{"version":"","methods":[{"name":"sendPoll","hasMultipart":true,"return_type":{"kind":"reference","name":"Message"},"args":[{"name":"options","required":true,"type":{"kind":"array","items":{"kind":"reference","name":"InputPollOption"}}}]}],"objects":[{"name":"Message","data":{"kind":"fields","fields":[]}},{"name":"InputPollOption","data":{"kind":"fields","fields":[]}},{"name":"PollOption","data":{"kind":"fields","fields":[]}}]}"#;
        let c = contract_from(ok_json);
        let profile = TeloxideProfile::default();
        assert!(
            build_schema(&c, &profile).is_ok(),
            "handwritten Vec carrier passes: {:?}",
            build_schema(&c, &profile).err()
        );
        // Flag flip true->false on an allowlisted method: detected.
        let flipped = ok_json.replace("\"hasMultipart\":true", "\"hasMultipart\":false");
        let c2 = contract_from(&flipped);
        assert!(
            build_schema(&c2, &profile).is_err(),
            "flag flip must be caught"
        );
        // Nested type mutation: carrier loses Input-likeness.
        let nested = ok_json.replacen("\"name\":\"InputPollOption\"", "\"name\":\"PollOption\"", 1);
        let c3 = contract_from(&nested);
        assert!(
            build_schema(&c3, &profile).is_err(),
            "non-Input nested carrier must be caught"
        );
        // Generic (non-allowlisted) multipart method without Input-like arg.
        let plain = r#"{"version":"","methods":[{"name":"sendWidget","hasMultipart":true,"return_type":{"kind":"bool"},"args":[{"name":"widget","required":true,"type":{"kind":"reference","name":"Poll"}}]}],"objects":[{"name":"Poll","data":{"kind":"fields","fields":[]}}]}"#;
        let c4 = contract_from(plain);
        assert!(build_schema(&c4, &profile).is_err());
    }
}
