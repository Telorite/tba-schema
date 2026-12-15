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

pub mod payloads;
pub mod requester;
pub mod types_check;

// ---------- generation infra (ported from teloxide codegen.rs) ----------

/// Format generated code with the caller-selected rustfmt binary and
/// config path (teloxide's `reformat` semantics, xshell-free).
/// The caller pins both: byte-parity requires the same rustfmt
/// version and the same `rustfmt.toml` as teloxide CI.
pub fn reformat(text: String, rustfmt: &str, rustfmt_toml: &std::path::Path) -> String {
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

    let mut child = Command::new(rustfmt)
        .arg("--config-path")
        .arg(rustfmt_toml)
        .arg("--config")
        .arg("fn_single_line=true")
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

fn field_doc(f: &Field, ctx: &DocLinkContext) -> Doc {
    doc_from(&f.description, &f.links, ctx)
}

/// Lower the shared Contract plus compatibility profile into
/// teloxide's `Schema` (pre-patch, mirroring `schema_from_ir::generate`).
/// Returns the schema and fallback diagnostics for every place
/// teloxide's historical silent fallbacks fired.
pub fn build_schema(
    contract: &Contract,
    profile: &TeloxideProfile,
) -> Result<(Schema, Vec<String>), String> {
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

    let mut methods = Vec::new();
    for method in &contract.methods {
        let empty_ov = MethodOverride::default();
        let ov = profile.methods.get(&method.name).unwrap_or(&empty_ov);
        let dest_ov = profile.destination_overrides.get(&method.name);

        let return_ty = match &ov.return_ty {
            Some(t) => t.clone(),
            None => dom_base(
                &method.return_ty,
                &format!("{}.<return>", method.name),
                &mut fallbacks,
            ),
        };

        let drop_params: BTreeSet<String> = dest_ov
            .map(|d| d.drop.iter().cloned().collect())
            .unwrap_or_default();
        let has_sibling = ov.sibling.is_some();
        let mut params = Vec::new();
        for arg in &method.args {
            let pname = arg.name.clone();
            if drop_params.contains(&pname) || (has_sibling && pname == "inline_message_id") {
                continue;
            }
            // patch_ty intentionally NOT applied here (see patch.rs
            // application in get_schema, exactly once).
            let ty = match ov.param_ty.get(&pname) {
                Some(t) => t.clone(),
                None => {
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

    // Synthetic teloxide-only methods: verbatim profile data,
    // appended after all IR methods, keys in sorted order.
    for (name, spec) in &profile.synthetic_methods {
        let _ = name;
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

/// Full teloxide pipeline: build then patch_schema then patch_ty,
/// mirroring `codegen::schema::get`.
pub fn get_schema(
    contract: &Contract,
    profile: &TeloxideProfile,
) -> Result<(Schema, Vec<String>), String> {
    validate_profile_patch_ty(profile)?;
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
            r#"{"version":"0","methods":[{"name":"doThing","return_type":{"kind":"bool","const":true},"args":[
              {"name":"chat_id","required":true,"type":{"kind":"or","items":[{"kind":"integer"},{"kind":"string"}]}},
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
                .any(|d| d.contains("doThing.chat_id") && d.contains("first alternative")),
            "{fallbacks:?}"
        );
    }

    #[test]
    fn profile_param_ty_and_synthetic_methods_apply() {
        let c = contract_from(
            r#"{"version":"0","methods":[{"name":"getThing","return_type":{"kind":"integer"},"args":[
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
}
