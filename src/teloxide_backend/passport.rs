// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `PassportElementError` family generation for the teloxide
//! backend (P3): teloxide restructures the documented union as a
//! wrapper struct `{ message, #[serde(flatten)] kind }` where
//! `kind` is a `#[serde(tag = "source")]` enum over nine member
//! structs (each omitting the `source` tag and the wrapper-owned
//! `message`), plus a `<Member>Type` field enum per member. All
//! data comes from the compatibility profile
//! (`tests/fixtures/teloxide-passport-profile.json`, extracted by
//! `research/p3_extract_passport.py`); the file scaffolding is
//! emitted from the templates here. The handwritten
//! `#[cfg(test)]` module is excluded from byte comparison by the
//! harness, as with InputMedia.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind, Ty};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PassportProfile {
    #[serde(default)]
    pub kind_enum_name: String,
    #[serde(default)]
    pub kind_attrs: Vec<String>,
    #[serde(default)]
    pub kind_variants: Vec<KindVariant>,
    #[serde(default)]
    pub file_order: Vec<String>,
    pub members: BTreeMap<String, MemberEntry>,
    #[serde(default)]
    pub type_enums: BTreeMap<String, TypeEnumEntry>,
    /// Source order of the `<Member>Type` enums.
    #[serde(default)]
    pub type_enum_order: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct KindVariant {
    pub variant: String,
    #[serde(rename = "type")]
    pub type_name: String,
    #[serde(default)]
    pub rename: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct MemberEntry {
    #[serde(default)]
    pub official_link: Option<String>,
    #[serde(default)]
    pub struct_doc: Option<String>,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
    pub r#impl: ImplEntry,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct ImplEntry {
    #[serde(default)]
    pub new: Option<NewEntry>,
    #[serde(default)]
    pub setters: BTreeMap<String, SetterEntry>,
    #[serde(default)]
    pub setter_order: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct NewEntry {
    #[serde(default)]
    pub generics: Option<String>,
    pub params: Vec<ParamEntry>,
    #[serde(default)]
    pub where_clause: Option<String>,
    #[serde(default)]
    pub init: Vec<InitEntry>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ParamEntry {
    pub name: String,
    #[serde(default)]
    pub raw: bool,
    #[serde(rename = "type")]
    pub ty: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct InitEntry {
    pub field: String,
    #[serde(default)]
    pub expr: Option<String>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct SetterEntry {
    #[serde(default)]
    pub raw_name: bool,
    #[serde(default)]
    pub must_use: bool,
    #[serde(default)]
    pub no_param: bool,
    #[serde(default)]
    pub generics: Option<String>,
    #[serde(default)]
    pub where_clause: Option<String>,
    #[serde(default)]
    pub param: Option<ParamEntry>,
    #[serde(default)]
    pub assigns: Vec<AssignEntry>,
    #[serde(default)]
    pub doc: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct AssignEntry {
    pub field: String,
    pub expr: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct FieldEntry {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub raw: bool,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub blank_before: bool,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct TypeEnumEntry {
    pub variants: Vec<String>,
    #[serde(default)]
    pub attrs: Vec<String>,
}

/// Pinned docs/attrs fingerprint (see `docs_fingerprint` in the parent module).
pub const PASSPORT_DOCS_SHA256: &str =
    "dbefed910566446790a9fe89906f35fa71a963e4783a8d79afe169f804508f0b";

fn docs_parts(profile: &PassportProfile) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    super::doc_part(&mut parts, "pp:kind_attrs", None, &profile.kind_attrs);
    for kv in &profile.kind_variants {
        super::doc_part(
            &mut parts,
            &format!("pp:kind_variant:{}", kv.variant),
            kv.rename.as_deref(),
            &[],
        );
    }
    for (ename, te) in &profile.type_enums {
        super::doc_part(&mut parts, &format!("pp:enum:{ename}"), None, &te.attrs);
    }
    for (mname, m) in &profile.members {
        super::doc_part(
            &mut parts,
            &format!("pp:{mname}:struct_doc"),
            m.struct_doc.as_deref(),
            &m.struct_attrs,
        );
        super::doc_part(
            &mut parts,
            &format!("pp:{mname}:official_link"),
            m.official_link.as_deref(),
            &[],
        );
        for (fname, f) in &m.fields {
            super::doc_part(
                &mut parts,
                &format!("pp:{mname}.{fname}"),
                f.doc.as_deref(),
                &f.attrs,
            );
        }
        for (sname, st) in &m.r#impl.setters {
            super::doc_part(
                &mut parts,
                &format!("pp:{mname}.setter:{sname}"),
                st.doc.as_deref(),
                &[],
            );
        }
    }
    parts
}

pub fn parse_passport_profile(text: &str) -> Result<PassportProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn doc_lines(out: &mut String, indent: &str, doc: Option<&String>, official: Option<&String>) {
    let mut emitted = false;
    if let Some(doc) = doc {
        for line in doc.lines() {
            if line.is_empty() {
                out.push_str(&format!("{indent}///\n"));
            } else if let Some(rest) = line.strip_prefix('/') {
                // teloxide has a `//// ...` doc line (four slashes);
                // preserve it byte-exactly instead of inserting a space.
                out.push_str(&format!("{indent}///{line}\n"));
                let _ = rest;
            } else {
                out.push_str(&format!("{indent}/// {line}\n"));
            }
            emitted = true;
        }
    }
    if let Some(link) = official {
        if !link.is_empty() {
            if emitted {
                out.push_str(&format!("{indent}///\n"));
            }
            out.push_str(&format!("{indent}/// [The official docs]({link}).\n"));
        }
    }
}

fn is_permutation_vec(order: &[String], want: &std::collections::BTreeSet<&str>) -> bool {
    let got: std::collections::BTreeSet<&str> = order.iter().map(|s| s.as_str()).collect();
    got == *want && order.len() == want.len()
}

fn validate(contract: &Contract, profile: &PassportProfile) -> Result<String, String> {
    super::check_docs_fingerprint("passport", &docs_parts(profile), PASSPORT_DOCS_SHA256)?;
    use std::collections::BTreeSet;
    if profile.file_order.is_empty() {
        return Err("passport profile: empty file_order".into());
    }
    let wrapper_name = profile.file_order[0].clone();
    if profile.kind_enum_name != format!("{wrapper_name}Kind") {
        return Err(format!(
            "passport profile: kind enum {:?} != {wrapper_name}Kind",
            profile.kind_enum_name
        ));
    }
    let file_set: BTreeSet<&str> = profile.file_order.iter().map(|s| s.as_str()).collect();
    if file_set.len() != profile.file_order.len() {
        return Err("passport profile: duplicate names in file_order".into());
    }
    // Kind variants must be exactly the non-wrapper members.
    let member_set: BTreeSet<&str> = profile
        .kind_variants
        .iter()
        .map(|v| v.type_name.as_str())
        .collect();
    let expect_set: BTreeSet<&str> = file_set
        .iter()
        .copied()
        .filter(|n| *n != wrapper_name)
        .collect();
    if member_set != expect_set {
        return Err(format!(
            "passport profile: kind variant types {member_set:?} != file members {expect_set:?}"
        ));
    }
    // Wrapper contract object is the documented union; its element
    // order must match the Kind variant order.
    let wrapper_obj = contract
        .objects
        .iter()
        .find(|o| o.name == wrapper_name)
        .ok_or_else(|| format!("contract has no object {wrapper_name}"))?;
    match &wrapper_obj.kind {
        ObjectKind::TaggedUnion {
            tag_field,
            variants,
        } => {
            if tag_field != "source" {
                return Err(format!(
                    "{wrapper_name}: contract tag_field {tag_field:?} != \"source\" (Kind enum tag)"
                ));
            }
            let contract_types: Vec<String> = variants.iter().map(|(_, t)| t.clone()).collect();
            let kind_types: Vec<String> = profile
                .kind_variants
                .iter()
                .map(|v| v.type_name.clone())
                .collect();
            if contract_types != kind_types {
                return Err(format!(
                    "{wrapper_name}: contract variants {contract_types:?} != kind variant order {kind_types:?}"
                ));
            }
            // Tag literals must agree with the Kind enum's serde
            // shape: explicit rename if present, else snake_case.
            for ((literal, _), v) in variants.iter().zip(profile.kind_variants.iter()) {
                let expect = match &v.rename {
                    Some(r) => r
                        .split('"')
                        .nth(1)
                        .ok_or_else(|| {
                            format!("{wrapper_name}.{}: bad rename attr {r}", v.variant)
                        })?
                        .to_string(),
                    None => {
                        let mut out_s = String::new();
                        for (i, c) in v.variant.chars().enumerate() {
                            if c.is_ascii_uppercase() && i > 0 {
                                out_s.push('_');
                            }
                            out_s.push(c.to_ascii_lowercase());
                        }
                        out_s
                    }
                };
                if *literal != expect {
                    return Err(format!(
                        "{wrapper_name}.{}: contract tag literal {literal:?} != kind serde name {expect:?}",
                        v.variant
                    ));
                }
            }
        }
        other => {
            return Err(format!(
                "{wrapper_name}: expected contract TaggedUnion, got {other:?}"
            ));
        }
    }
    // Wrapper profile entry: fields exactly {message, kind}; kind's
    // type is the kind enum.
    let wrapper = profile
        .members
        .get(&wrapper_name)
        .ok_or_else(|| format!("passport profile: no wrapper entry {wrapper_name}"))?;
    if wrapper.fields.len() != 2
        || !wrapper.fields.contains_key("message")
        || !wrapper.fields.contains_key("kind")
    {
        return Err(format!(
            "{wrapper_name}: wrapper fields must be exactly message+kind"
        ));
    }
    super::check_profile_ty(
        &wrapper_name,
        "message",
        &wrapper.fields["message"].ty,
        PASSPORT_PROFILE_TY_PINS,
    )?;
    if wrapper.fields["kind"].ty != profile.kind_enum_name {
        return Err(format!(
            "{wrapper_name}.kind: type {:?} != kind enum {:?}",
            wrapper.fields["kind"].ty, profile.kind_enum_name
        ));
    }
    // Wire-critical attrs are load-bearing serde semantics; a
    // profile that drops/alters them must fail here, not emit a
    // differently-shaped wire format.
    for required in [
        "#[serde(tag = \"source\")]",
        "#[serde(rename_all = \"snake_case\")]",
    ] {
        if !profile.kind_attrs.iter().any(|a| a == required) {
            return Err(format!(
                "passport profile: kind_attrs missing {required} (wire-critical)"
            ));
        }
    }
    if wrapper.fields["kind"].attrs != ["#[serde(flatten)]"] {
        return Err(format!(
            "{wrapper_name}.kind: attrs pinned exactly to #[serde(flatten)] (wire-critical)"
        ));
    }
    {
        let want: BTreeSet<&str> = ["message", "kind"].into_iter().collect();
        if !is_permutation_vec(&wrapper.field_order, &want) {
            return Err(format!(
                "{wrapper_name}: field_order {:?} is not a permutation of [message, kind]",
                wrapper.field_order
            ));
        }
    }
    // No orphan members; member order after wrapper == Kind order.
    {
        let member_keys: BTreeSet<&str> = profile.members.keys().map(|s| s.as_str()).collect();
        if member_keys != file_set {
            return Err(format!(
                "passport profile: members {member_keys:?} != file_order {file_set:?} (orphans/missing)"
            ));
        }
        let file_members: Vec<&str> = profile
            .file_order
            .iter()
            .skip(1)
            .map(|s| s.as_str())
            .collect();
        let kind_types: Vec<&str> = profile
            .kind_variants
            .iter()
            .map(|v| v.type_name.as_str())
            .collect();
        if file_members != kind_types {
            return Err(format!(
                "passport profile: file member order {file_members:?} != kind variant order {kind_types:?}"
            ));
        }
    }
    // Members vs contract (minus const `source` tag and wrapper `message`).
    for name in &profile.file_order {
        let entry = profile
            .members
            .get(name)
            .ok_or_else(|| format!("passport profile: {name} in file_order but no entry"))?;
        if name != &wrapper_name {
            let obj = contract
                .objects
                .iter()
                .find(|o| &o.name == name)
                .ok_or_else(|| format!("contract has no object {name}"))?;
            let ObjectKind::Struct(cfields) = &obj.kind else {
                return Err(format!("{name} is not a struct object in the contract"));
            };
            if cfields.iter().any(|f| {
                f.name == "source"
                    && matches!(
                        &f.ty,
                        crate::contract::Ty::Str {
                            const_value: Some(_),
                            ..
                        }
                    )
            }) {
                super::pin_discriminator_literal(contract, name, "source")?;
            }
            if let Some(spec) = passport_member_spec(name) {
                super::pin_field_kinds(name, cfields, spec)?;
            }
            let want: BTreeSet<&str> = cfields
                .iter()
                .filter(|f| {
                    !(f.name == "source"
                        && matches!(
                            &f.ty,
                            Ty::Str {
                                const_value: Some(_),
                                ..
                            }
                        ))
                        && f.name != "message"
                })
                .map(|f| f.name.as_str())
                .collect();
            let got: BTreeSet<&str> = entry.fields.keys().map(|s| s.as_str()).collect();
            if got != want {
                return Err(format!(
                    "{name}: profile fields {got:?} != contract fields minus source/message {want:?}"
                ));
            }
            if !is_permutation_vec(&entry.field_order, &want) {
                return Err(format!(
                    "{name}: field_order is not a permutation of its fields"
                ));
            }
            for (fname, f) in &entry.fields {
                super::check_profile_ty(name, fname, &f.ty, PASSPORT_PROFILE_TY_PINS)?;
            }
            // The member's `type` field must be typed by its <Member>Type enum.
            if let Some(tf) = entry.fields.get("type") {
                let enum_name = format!("{name}Type");
                if tf.ty != enum_name {
                    return Err(format!(
                        "{name}.type: type {:?} != expected {enum_name}",
                        tf.ty
                    ));
                }
                if !profile.type_enums.contains_key(&enum_name) {
                    return Err(format!("{name}: no {enum_name} in type_enums"));
                }
            }
        }
        // impl validation (all members incl. wrapper)
        let setter_set: BTreeSet<&str> = entry.r#impl.setters.keys().map(|s| s.as_str()).collect();
        if !entry.r#impl.setter_order.is_empty()
            && !is_permutation_vec(&entry.r#impl.setter_order, &setter_set)
        {
            return Err(format!(
                "{name}: setter_order is not a permutation of setters"
            ));
        }
        if entry.r#impl.setter_order.is_empty() && !setter_set.is_empty() {
            return Err(format!("{name}: setters captured without setter_order"));
        }
        for (sname, st) in &entry.r#impl.setters {
            if let Some(param) = &st.param {
                super::check_profile_ty(name, sname, &param.ty, PASSPORT_SETTER_TY_PINS)?;
            }
            if let Some((_, _, pin_mu, pin_rn, pin_pr, pin_as)) = PASSPORT_SETTER_MISC_PINS
                .iter()
                .find(|(m, s, _, _, _, _)| *m == name.as_str() && *s == sname.as_str())
            {
                let b = |v: bool| if v { "true" } else { "false" };
                let praw = match &st.param {
                    Some(p) => b(p.raw),
                    None => "-",
                };
                let assigns_ser = st
                    .assigns
                    .iter()
                    .map(|a| format!("{}={}", a.field, a.expr))
                    .collect::<Vec<_>>()
                    .join(";");
                if b(st.must_use) != *pin_mu
                    || b(st.raw_name) != *pin_rn
                    || praw != *pin_pr
                    || assigns_ser != *pin_as
                {
                    return Err(format!(
                        "{name}.{sname}: setter misc (must_use, raw_name, param_raw, assigns) != pinned (semantic precondition)"
                    ));
                }
            }
            if let Some((_, _, pin_gen, pin_where)) = PASSPORT_SETTER_SIG_PINS
                .iter()
                .find(|(m, s, _, _)| *m == name.as_str() && *s == sname.as_str())
            {
                if st.generics.as_deref().unwrap_or("") != *pin_gen
                    || st.where_clause.as_deref().unwrap_or("") != *pin_where
                {
                    return Err(format!(
                        "{name}.{sname}: setter (generics, where_clause) != pinned ({pin_gen},{pin_where}) (semantic precondition)"
                    ));
                }
            }
            if st.assigns.is_empty() {
                return Err(format!(
                    "{name}.{sname}: setter without captured assignment in profile"
                ));
            }
            // Raw-identifier consistency: a raw field's setter must
            // also be raw-named.
            if entry.fields.get(sname).is_some_and(|f| f.raw) && !st.raw_name {
                return Err(format!(
                    "{name}.{sname}: field is raw (r#{sname}) but setter name is not"
                ));
            }
            if st.no_param && st.param.is_some() {
                return Err(format!(
                    "{name}.{sname}: no_param setter with a captured param (inconsistent profile)"
                ));
            }
            let param_root: Option<&str> = st.param.as_ref().map(|p| p.name.as_str());
            for a in &st.assigns {
                if !entry.fields.contains_key(&a.field) {
                    return Err(format!(
                        "{name}.{sname}: assign to unknown field {}",
                        a.field
                    ));
                }
                // Assign exprs rooted at an identifier (val, x.into())
                // must reference the setter's own param.
                if let Some(root) = a
                    .expr
                    .split('.')
                    .next()
                    .and_then(|h| h.split_whitespace().next())
                {
                    let root = root.trim_start_matches("r#");
                    let is_ident = root
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                        && root.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                    if is_ident && !matches!(root, "true" | "false") && Some(root) != param_root {
                        return Err(format!(
                            "{name}.{sname}: assign expr {:?} roots at {root:?}, not the setter param {param_root:?}",
                            a.expr
                        ));
                    }
                }
            }
        }
        if PASSPORT_NEW_SIG_PINS
            .iter()
            .any(|(m, _, _)| *m == name.as_str())
            && entry.r#impl.new.is_none()
        {
            return Err(format!(
                "{name}: new() deleted but pinned (semantic precondition)"
            ));
        }
        if let Some(new) = &entry.r#impl.new {
            if let Some((_, pin_praws, pin_inits)) = PASSPORT_NEW_MISC_PINS
                .iter()
                .find(|(m, _, _)| *m == name.as_str())
            {
                let praws = new
                    .params
                    .iter()
                    .map(|p| format!("{}={}", p.name, if p.raw { "true" } else { "false" }))
                    .collect::<Vec<_>>()
                    .join(",");
                let inits = new
                    .init
                    .iter()
                    .map(|e| format!("{}={}", e.field, e.expr.as_deref().unwrap_or("<none>")))
                    .collect::<Vec<_>>()
                    .join(";");
                if praws != *pin_praws || inits != *pin_inits {
                    return Err(format!(
                        "{name}: new() (params raw, init exprs) != pinned (semantic precondition)"
                    ));
                }
            }
            if let Some((_, pin_gen, pin_where)) = PASSPORT_NEW_SIG_PINS
                .iter()
                .find(|(m, _, _)| *m == name.as_str())
            {
                if new.generics.as_deref().unwrap_or("") != *pin_gen
                    || new.where_clause.as_deref().unwrap_or("") != *pin_where
                {
                    return Err(format!(
                        "{name}: new() (generics, where_clause) != pinned ({pin_gen},{pin_where}) (semantic precondition)"
                    ));
                }
            }
            let param_names: BTreeSet<&str> = new.params.iter().map(|p| p.name.as_str()).collect();
            if param_names.len() != new.params.len() {
                return Err(format!("{name}: duplicate new() params"));
            }
            let field_set: BTreeSet<&str> = entry.fields.keys().map(|s| s.as_str()).collect();
            let init_fields: Vec<String> = new.init.iter().map(|e| e.field.clone()).collect();
            if !is_permutation_vec(&init_fields, &field_set) {
                return Err(format!(
                    "{name}: new init fields {init_fields:?} are not a permutation of struct fields"
                ));
            }
            for p in &new.params {
                super::check_profile_ty(name, &p.name, &p.ty, PASSPORT_NEW_PARAM_TY_PINS)?;
                if entry.fields.get(&p.name).is_some_and(|f| f.raw) && !p.raw {
                    return Err(format!(
                        "{name}: field {} is raw but new() param is not",
                        p.name
                    ));
                }
            }
            for e in &new.init {
                if e.expr.is_none() && !param_names.contains(e.field.as_str()) {
                    return Err(format!(
                        "{name}: shorthand init {} is not a new() param",
                        e.field
                    ));
                }
                if let Some(expr) = &e.expr {
                    if let Some(root) = expr
                        .split('.')
                        .next()
                        .and_then(|h| h.split_whitespace().next())
                    {
                        let root = root.trim_start_matches("r#");
                        let is_ident = root
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                            && root.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                        if is_ident && !param_names.contains(root) {
                            return Err(format!(
                                "{name}: init expr {expr:?} for {} roots at {root:?}, not a new() param",
                                e.field
                            ));
                        }
                    }
                }
            }
        }
    }
    // Every type enum must be the `type` field type of exactly one
    // (non-wrapper) member, with non-empty unique variants.
    for (ename, te) in &profile.type_enums {
        let expect_member = ename.strip_suffix("Type").unwrap_or(ename);
        let member = profile.members.get(expect_member).ok_or_else(|| {
            format!("passport profile: type enum {ename} has no member {expect_member}")
        })?;
        if expect_member == wrapper_name || member.fields.get("type").is_none_or(|f| f.ty != *ename)
        {
            return Err(format!(
                "passport profile: type enum {ename} is not the type-field type of {expect_member}"
            ));
        }
        let vset: BTreeSet<&str> = te.variants.iter().map(|s| s.as_str()).collect();
        if vset.len() != te.variants.len() || te.variants.is_empty() {
            return Err(format!(
                "passport profile: type enum {ename} variants empty or duplicated"
            ));
        }
    }
    Ok(wrapper_name)
}

fn field_name(f: &FieldEntry, name: &str) -> String {
    if f.raw {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

fn param_name(p: &ParamEntry) -> String {
    if p.raw {
        format!("r#{}", p.name)
    } else {
        p.name.clone()
    }
}

fn emit_impl(out: &mut String, type_name: &str, entry: &MemberEntry) -> Result<(), String> {
    out.push_str(&format!("\nimpl {type_name} {{\n"));
    let mut first = true;
    if let Some(new) = &entry.r#impl.new {
        first = false;
        let generics = match &new.generics {
            Some(g) => format!("<{g}>"),
            None => String::new(),
        };
        let params: Vec<String> = new
            .params
            .iter()
            .map(|p| format!("{}: {}", param_name(p), p.ty))
            .collect();
        let where_part = match &new.where_clause {
            Some(w) => format!("\n    where\n        {w},"),
            None => String::new(),
        };
        let mut init_parts: Vec<String> = Vec::new();
        for e in &new.init {
            let fname = if entry.fields.get(&e.field).is_some_and(|f| f.raw) {
                format!("r#{}", e.field)
            } else {
                e.field.clone()
            };
            match &e.expr {
                Some(expr) => init_parts.push(format!("{fname}: {expr}")),
                None => init_parts.push(fname),
            }
        }
        out.push_str(&format!(
            "    pub fn new{generics}({}) -> Self{where_part} {{\n        Self {{ {} }}\n    }}\n",
            params.join(", "),
            init_parts.join(", ")
        ));
    }
    for sname in &entry.r#impl.setter_order {
        let st = entry
            .r#impl
            .setters
            .get(sname)
            .ok_or_else(|| format!("{type_name}.{sname}: in setter_order but no entry"))?;
        if !first {
            out.push('\n');
        }
        first = false;
        doc_lines(out, "    ", st.doc.as_ref(), None);
        if st.must_use {
            out.push_str("    #[must_use]\n");
        }
        let fn_name = if st.raw_name {
            format!("r#{sname}")
        } else {
            sname.to_string()
        };
        let generics = match &st.generics {
            Some(g) => format!("<{g}>"),
            None => String::new(),
        };
        let where_part = match &st.where_clause {
            Some(w) => format!("\n    where\n        {w},"),
            None => String::new(),
        };
        let mut body = String::new();
        for a in &st.assigns {
            let fname = if entry.fields.get(&a.field).is_some_and(|f| f.raw) {
                format!("r#{}", a.field)
            } else {
                a.field.clone()
            };
            body.push_str(&format!("        self.{fname} = {};\n", a.expr));
        }
        if st.no_param {
            out.push_str(&format!(
                "    pub fn {fn_name}{generics}(mut self) -> Self{where_part} {{\n{body}        self\n    }}\n"
            ));
        } else {
            let p = st
                .param
                .as_ref()
                .ok_or_else(|| format!("{type_name}.{sname}: setter without captured param"))?;
            out.push_str(&format!(
                "    pub fn {fn_name}{generics}(mut self, {}: {}) -> Self{where_part} {{\n{body}        self\n    }}\n",
                param_name(p),
                p.ty
            ));
        }
    }
    out.push_str("}\n");
    Ok(())
}

/// Typed contract pins per member object (kind + requiredness for
/// every field), generated from the pinned teloxide IR.
/// Pinned profile field types for PassportElementError members, generated from `teloxide-passport-profile.json`.
pub const PASSPORT_PROFILE_TY_PINS: &[(&str, &str, &str)] = &[
    ("PassportElementError", "kind", "PassportElementErrorKind"),
    ("PassportElementError", "message", "String"),
    ("PassportElementErrorDataField", "data_hash", "String"),
    ("PassportElementErrorDataField", "field_name", "String"),
    (
        "PassportElementErrorDataField",
        "type",
        "PassportElementErrorDataFieldType",
    ),
    ("PassportElementErrorFile", "file_hash", "String"),
    (
        "PassportElementErrorFile",
        "type",
        "PassportElementErrorFileType",
    ),
    ("PassportElementErrorFiles", "file_hashes", "Vec<String>"),
    (
        "PassportElementErrorFiles",
        "type",
        "PassportElementErrorFilesType",
    ),
    ("PassportElementErrorFrontSide", "file_hash", "String"),
    (
        "PassportElementErrorFrontSide",
        "type",
        "PassportElementErrorFrontSideType",
    ),
    ("PassportElementErrorReverseSide", "file_hash", "String"),
    (
        "PassportElementErrorReverseSide",
        "type",
        "PassportElementErrorReverseSideType",
    ),
    ("PassportElementErrorSelfie", "file_hash", "String"),
    (
        "PassportElementErrorSelfie",
        "type",
        "PassportElementErrorSelfieType",
    ),
    ("PassportElementErrorTranslationFile", "file_hash", "String"),
    (
        "PassportElementErrorTranslationFile",
        "type",
        "PassportElementErrorTranslationFileType",
    ),
    (
        "PassportElementErrorTranslationFiles",
        "file_hashes",
        "Vec<String>",
    ),
    (
        "PassportElementErrorTranslationFiles",
        "type",
        "PassportElementErrorTranslationFilesType",
    ),
    ("PassportElementErrorUnspecified", "element_hash", "String"),
    (
        "PassportElementErrorUnspecified",
        "type",
        "PassportElementErrorUnspecifiedType",
    ),
];

/// Pinned setter param types, generated from `teloxide-passport-profile.json`.
pub const PASSPORT_SETTER_TY_PINS: &[(&str, &str, &str)] = &[
    ("PassportElementError", "kind", "PassportElementErrorKind"),
    ("PassportElementError", "message", "S"),
    ("PassportElementErrorDataField", "data_hash", "S"),
    ("PassportElementErrorDataField", "field_name", "S"),
    (
        "PassportElementErrorDataField",
        "type",
        "PassportElementErrorDataFieldType",
    ),
    ("PassportElementErrorFile", "file_hash", "S"),
    (
        "PassportElementErrorFile",
        "type",
        "PassportElementErrorFileType",
    ),
    ("PassportElementErrorFiles", "file_hashes", "S"),
    (
        "PassportElementErrorFiles",
        "type",
        "PassportElementErrorFilesType",
    ),
    ("PassportElementErrorFrontSide", "file_hash", "S"),
    (
        "PassportElementErrorFrontSide",
        "type",
        "PassportElementErrorFrontSideType",
    ),
    ("PassportElementErrorReverseSide", "file_hash", "S"),
    (
        "PassportElementErrorReverseSide",
        "type",
        "PassportElementErrorReverseSideType",
    ),
    ("PassportElementErrorSelfie", "file_hash", "S"),
    (
        "PassportElementErrorSelfie",
        "type",
        "PassportElementErrorSelfieType",
    ),
    ("PassportElementErrorTranslationFile", "file_hash", "S"),
    (
        "PassportElementErrorTranslationFile",
        "type",
        "PassportElementErrorTranslationFileType",
    ),
    ("PassportElementErrorTranslationFiles", "file_hashes", "S"),
    (
        "PassportElementErrorTranslationFiles",
        "type",
        "PassportElementErrorTranslationFilesType",
    ),
    ("PassportElementErrorUnspecified", "element_hash", "S"),
    (
        "PassportElementErrorUnspecified",
        "type",
        "PassportElementErrorUnspecifiedType",
    ),
];

/// Pinned new() param types, generated from `teloxide-passport-profile.json`.
pub const PASSPORT_NEW_PARAM_TY_PINS: &[(&str, &str, &str)] = &[
    ("PassportElementError", "message", "S"),
    ("PassportElementError", "kind", "PassportElementErrorKind"),
    (
        "PassportElementErrorDataField",
        "type",
        "PassportElementErrorDataFieldType",
    ),
    ("PassportElementErrorDataField", "field_name", "S1"),
    ("PassportElementErrorDataField", "data_hash", "S2"),
    (
        "PassportElementErrorFile",
        "type",
        "PassportElementErrorFileType",
    ),
    ("PassportElementErrorFile", "file_hash", "S"),
    (
        "PassportElementErrorFiles",
        "type",
        "PassportElementErrorFilesType",
    ),
    ("PassportElementErrorFiles", "file_hashes", "S"),
    (
        "PassportElementErrorFrontSide",
        "type",
        "PassportElementErrorFrontSideType",
    ),
    ("PassportElementErrorFrontSide", "file_hash", "S"),
    (
        "PassportElementErrorReverseSide",
        "type",
        "PassportElementErrorReverseSideType",
    ),
    ("PassportElementErrorReverseSide", "file_hash", "S"),
    (
        "PassportElementErrorSelfie",
        "type",
        "PassportElementErrorSelfieType",
    ),
    ("PassportElementErrorSelfie", "file_hash", "S"),
    (
        "PassportElementErrorTranslationFile",
        "type",
        "PassportElementErrorTranslationFileType",
    ),
    ("PassportElementErrorTranslationFile", "file_hash", "S"),
    (
        "PassportElementErrorTranslationFiles",
        "type",
        "PassportElementErrorTranslationFilesType",
    ),
    ("PassportElementErrorTranslationFiles", "file_hashes", "S"),
    (
        "PassportElementErrorUnspecified",
        "type",
        "PassportElementErrorUnspecifiedType",
    ),
    ("PassportElementErrorUnspecified", "file_hash", "S"),
];

/// Pinned setter (generics, where_clause), generated from `teloxide-passport-profile.json`.
pub const PASSPORT_SETTER_SIG_PINS: &[(&str, &str, &str, &str)] = &[
    ("PassportElementError", "kind", "", ""),
    ("PassportElementError", "message", "S", "S: Into<String>"),
    (
        "PassportElementErrorDataField",
        "data_hash",
        "S",
        "S: Into<String>",
    ),
    (
        "PassportElementErrorDataField",
        "field_name",
        "S",
        "S: Into<String>",
    ),
    ("PassportElementErrorDataField", "type", "", ""),
    (
        "PassportElementErrorFile",
        "file_hash",
        "S",
        "S: Into<String>",
    ),
    ("PassportElementErrorFile", "type", "", ""),
    (
        "PassportElementErrorFiles",
        "file_hashes",
        "S",
        "S: IntoIterator<Item = String>",
    ),
    ("PassportElementErrorFiles", "type", "", ""),
    (
        "PassportElementErrorFrontSide",
        "file_hash",
        "S",
        "S: Into<String>",
    ),
    ("PassportElementErrorFrontSide", "type", "", ""),
    (
        "PassportElementErrorReverseSide",
        "file_hash",
        "S",
        "S: Into<String>",
    ),
    ("PassportElementErrorReverseSide", "type", "", ""),
    (
        "PassportElementErrorSelfie",
        "file_hash",
        "S",
        "S: Into<String>",
    ),
    ("PassportElementErrorSelfie", "type", "", ""),
    (
        "PassportElementErrorTranslationFile",
        "file_hash",
        "S",
        "S: Into<String>",
    ),
    ("PassportElementErrorTranslationFile", "type", "", ""),
    (
        "PassportElementErrorTranslationFiles",
        "file_hashes",
        "S",
        "S: IntoIterator<Item = String>",
    ),
    ("PassportElementErrorTranslationFiles", "type", "", ""),
    (
        "PassportElementErrorUnspecified",
        "element_hash",
        "S",
        "S: Into<String>",
    ),
    ("PassportElementErrorUnspecified", "type", "", ""),
];

/// Pinned new() (generics, where_clause) per member, generated from `teloxide-passport-profile.json`.
pub const PASSPORT_NEW_SIG_PINS: &[(&str, &str, &str)] = &[
    ("PassportElementError", "S", "S: Into<String>"),
    (
        "PassportElementErrorDataField",
        "S1, S2",
        "S1: Into<String>, S2: Into<String>",
    ),
    ("PassportElementErrorFile", "S", "S: Into<String>"),
    (
        "PassportElementErrorFiles",
        "S",
        "S: IntoIterator<Item = String>",
    ),
    ("PassportElementErrorFrontSide", "S", "S: Into<String>"),
    ("PassportElementErrorReverseSide", "S", "S: Into<String>"),
    ("PassportElementErrorSelfie", "S", "S: Into<String>"),
    (
        "PassportElementErrorTranslationFile",
        "S",
        "S: Into<String>",
    ),
    (
        "PassportElementErrorTranslationFiles",
        "S",
        "S: IntoIterator<Item = String>",
    ),
    ("PassportElementErrorUnspecified", "S", "S: Into<String>"),
];

/// Pinned setter (must_use, raw_name, param_raw, assigns), generated from `teloxide-passport-profile.json`.
pub const PASSPORT_SETTER_MISC_PINS: &[(&str, &str, &str, &str, &str, &str)] = &[
    (
        "PassportElementError",
        "kind",
        "true",
        "false",
        "false",
        "kind=val",
    ),
    (
        "PassportElementError",
        "message",
        "false",
        "false",
        "false",
        "message=val.into()",
    ),
    (
        "PassportElementErrorDataField",
        "data_hash",
        "false",
        "false",
        "false",
        "data_hash=val.into()",
    ),
    (
        "PassportElementErrorDataField",
        "field_name",
        "false",
        "false",
        "false",
        "field_name=val.into()",
    ),
    (
        "PassportElementErrorDataField",
        "type",
        "true",
        "true",
        "false",
        "type=val",
    ),
    (
        "PassportElementErrorFile",
        "file_hash",
        "false",
        "false",
        "false",
        "file_hash=val.into()",
    ),
    (
        "PassportElementErrorFile",
        "type",
        "true",
        "true",
        "false",
        "type=val",
    ),
    (
        "PassportElementErrorFiles",
        "file_hashes",
        "false",
        "false",
        "false",
        "file_hashes=val.into_iter().collect()",
    ),
    (
        "PassportElementErrorFiles",
        "type",
        "true",
        "true",
        "false",
        "type=val",
    ),
    (
        "PassportElementErrorFrontSide",
        "file_hash",
        "false",
        "false",
        "false",
        "file_hash=val.into()",
    ),
    (
        "PassportElementErrorFrontSide",
        "type",
        "true",
        "true",
        "false",
        "type=val",
    ),
    (
        "PassportElementErrorReverseSide",
        "file_hash",
        "false",
        "false",
        "false",
        "file_hash=val.into()",
    ),
    (
        "PassportElementErrorReverseSide",
        "type",
        "true",
        "true",
        "false",
        "type=val",
    ),
    (
        "PassportElementErrorSelfie",
        "file_hash",
        "false",
        "false",
        "false",
        "file_hash=val.into()",
    ),
    (
        "PassportElementErrorSelfie",
        "type",
        "true",
        "true",
        "false",
        "type=val",
    ),
    (
        "PassportElementErrorTranslationFile",
        "file_hash",
        "false",
        "false",
        "false",
        "file_hash=val.into()",
    ),
    (
        "PassportElementErrorTranslationFile",
        "type",
        "true",
        "true",
        "false",
        "type=val",
    ),
    (
        "PassportElementErrorTranslationFiles",
        "file_hashes",
        "false",
        "false",
        "false",
        "file_hashes=val.into_iter().collect()",
    ),
    (
        "PassportElementErrorTranslationFiles",
        "type",
        "true",
        "true",
        "false",
        "type=val",
    ),
    (
        "PassportElementErrorUnspecified",
        "element_hash",
        "false",
        "false",
        "false",
        "element_hash=val.into()",
    ),
    (
        "PassportElementErrorUnspecified",
        "type",
        "true",
        "true",
        "false",
        "type=val",
    ),
];

/// Pinned new() (params raw flags, init exprs), generated from `teloxide-passport-profile.json`.
pub const PASSPORT_NEW_MISC_PINS: &[(&str, &str, &str)] = &[
    (
        "PassportElementError",
        "message=false,kind=false",
        "message=message.into();kind=<none>",
    ),
    (
        "PassportElementErrorDataField",
        "type=true,field_name=false,data_hash=false",
        "type=<none>;field_name=field_name.into();data_hash=data_hash.into()",
    ),
    (
        "PassportElementErrorFile",
        "type=true,file_hash=false",
        "type=<none>;file_hash=file_hash.into()",
    ),
    (
        "PassportElementErrorFiles",
        "type=true,file_hashes=false",
        "type=<none>;file_hashes=file_hashes.into_iter().collect()",
    ),
    (
        "PassportElementErrorFrontSide",
        "type=true,file_hash=false",
        "type=<none>;file_hash=file_hash.into()",
    ),
    (
        "PassportElementErrorReverseSide",
        "type=true,file_hash=false",
        "type=<none>;file_hash=file_hash.into()",
    ),
    (
        "PassportElementErrorSelfie",
        "type=true,file_hash=false",
        "type=<none>;file_hash=file_hash.into()",
    ),
    (
        "PassportElementErrorTranslationFile",
        "type=true,file_hash=false",
        "type=<none>;file_hash=file_hash.into()",
    ),
    (
        "PassportElementErrorTranslationFiles",
        "type=true,file_hashes=false",
        "type=<none>;file_hashes=file_hashes.into_iter().collect()",
    ),
    (
        "PassportElementErrorUnspecified",
        "type=true,file_hash=false",
        "type=<none>;element_hash=file_hash.into()",
    ),
];

fn passport_member_spec(type_name: &str) -> Option<&'static [(&'static str, &'static str, bool)]> {
    Some(match type_name {
        "PassportElementErrorDataField" => &[
            ("source", "string", true),
            ("type", "string", true),
            ("field_name", "string", true),
            ("data_hash", "string", true),
            ("message", "string", true),
        ],
        "PassportElementErrorFile" => &[
            ("source", "string", true),
            ("type", "string", true),
            ("file_hash", "string", true),
            ("message", "string", true),
        ],
        "PassportElementErrorFiles" => &[
            ("source", "string", true),
            ("type", "string", true),
            ("file_hashes", "array:string", true),
            ("message", "string", true),
        ],
        "PassportElementErrorFrontSide" => &[
            ("source", "string", true),
            ("type", "string", true),
            ("file_hash", "string", true),
            ("message", "string", true),
        ],
        "PassportElementErrorReverseSide" => &[
            ("source", "string", true),
            ("type", "string", true),
            ("file_hash", "string", true),
            ("message", "string", true),
        ],
        "PassportElementErrorSelfie" => &[
            ("source", "string", true),
            ("type", "string", true),
            ("file_hash", "string", true),
            ("message", "string", true),
        ],
        "PassportElementErrorTranslationFile" => &[
            ("source", "string", true),
            ("type", "string", true),
            ("file_hash", "string", true),
            ("message", "string", true),
        ],
        "PassportElementErrorTranslationFiles" => &[
            ("source", "string", true),
            ("type", "string", true),
            ("file_hashes", "array:string", true),
            ("message", "string", true),
        ],
        "PassportElementErrorUnspecified" => &[
            ("source", "string", true),
            ("type", "string", true),
            ("element_hash", "string", true),
            ("message", "string", true),
        ],
        _ => return None,
    })
}

pub fn generate_passport_file(
    contract: &Contract,
    profile: &PassportProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_passport(contract, profile, rustfmt, rustfmt_toml, false)
}

/// Generate the corrected Unspecified error element domain, sharing the
/// canonical discriminator emitted by the current encrypted-element lane.
pub fn generate_passport_current_file(
    contract: &Contract,
    profile: &PassportProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_passport(contract, profile, rustfmt, rustfmt_toml, true)
}

fn generate_passport(
    contract: &Contract,
    profile: &PassportProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
    canonical_element_type: bool,
) -> Result<String, String> {
    let wrapper_name = validate(contract, profile)?;
    let mut out = String::new();
    out.push_str("use serde::{Deserialize, Serialize};\n\n");

    // ---- wrapper ----
    let wrapper = &profile.members[&wrapper_name];
    doc_lines(
        &mut out,
        "",
        wrapper.struct_doc.as_ref(),
        wrapper.official_link.as_ref(),
    );
    for a in &wrapper.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!("pub struct {wrapper_name} {{\n"));
    for (i, fname) in wrapper.field_order.iter().enumerate() {
        let f = &wrapper.fields[fname];
        if i > 0 && f.blank_before {
            out.push('\n');
        }
        doc_lines(&mut out, "    ", f.doc.as_ref(), None);
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    pub {}: {},\n", field_name(f, fname), f.ty));
    }
    out.push_str("}\n");
    emit_impl(&mut out, &wrapper_name, wrapper)?;
    out.push('\n');

    // ---- Kind enum ----
    for a in &profile.kind_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!("pub enum {} {{\n", profile.kind_enum_name));
    for v in &profile.kind_variants {
        if let Some(rename) = &v.rename {
            out.push_str(&format!("    {rename}\n"));
        }
        out.push_str(&format!("    {}({}),\n", v.variant, v.type_name));
    }
    out.push_str("}\n\n");

    // ---- members ----
    for name in profile.file_order.iter().skip(1) {
        let entry = &profile.members[name];
        doc_lines(
            &mut out,
            "",
            entry.struct_doc.as_ref(),
            entry.official_link.as_ref(),
        );
        for a in &entry.struct_attrs {
            out.push_str(&format!("{a}\n"));
        }
        out.push_str(&format!("pub struct {name} {{\n"));
        for (i, fname) in entry.field_order.iter().enumerate() {
            let f = &entry.fields[fname];
            if i > 0 && f.blank_before {
                out.push('\n');
            }
            doc_lines(&mut out, "    ", f.doc.as_ref(), None);
            for a in &f.attrs {
                out.push_str(&format!("    {a}\n"));
            }
            out.push_str(&format!("    pub {}: {},\n", field_name(f, fname), f.ty));
        }
        out.push_str("}\n");
        emit_impl(&mut out, name, entry)?;
        out.push('\n');
    }

    // ---- <Member>Type enums (captured source order) ----
    let enum_order: Vec<String> = if !profile.type_enum_order.is_empty() {
        profile.type_enum_order.clone()
    } else {
        profile
            .file_order
            .iter()
            .skip(1)
            .map(|n| format!("{n}Type"))
            .collect()
    };
    if enum_order.len() != profile.type_enums.len() {
        return Err(format!(
            "passport profile: type_enum_order has {} entries for {} type enums",
            enum_order.len(),
            profile.type_enums.len()
        ));
    }
    for enum_name in &enum_order {
        if canonical_element_type && enum_name == "PassportElementErrorUnspecifiedType" {
            out.push_str(r###"/// Type of the passport element this error refers to: one of the 13
/// element types ([`crate::types::PassportElementType`]), *not* an error
/// source. This name is an alias of the canonical discriminator so the
/// element list has a single owner.
pub use super::encrypted_passport_element::PassportElementType as PassportElementErrorUnspecifiedType;
"###);
            continue;
        }
        let te = profile
            .type_enums
            .get(enum_name.as_str())
            .ok_or_else(|| format!("no {enum_name} in type_enums"))?;
        for a in &te.attrs {
            out.push_str(&format!("{a}\n"));
        }
        out.push_str(&format!("pub enum {enum_name} {{\n"));
        for v in &te.variants {
            out.push_str(&format!("    {v},\n"));
        }
        out.push_str("}\n\n");
    }

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
