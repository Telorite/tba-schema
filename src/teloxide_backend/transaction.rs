// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `TransactionPartner` family generation for the teloxide
//! backend (P3): the tagged `TransactionPartner` enum, the
//! `TransactionPartnerUser` wrapper with its flattened
//! transaction-type kind enum (four payload structs, one unit
//! variant), Deref + kind getters, and the remaining partner
//! structs. Data comes from
//! `tests/fixtures/teloxide-transaction-profile.json`
//! (extracted by `research/p3_extract_transaction.py`);
//! getter bodies are generated from the pinned variant mapping.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TransactionProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub items: Vec<ItemEntry>,
    #[serde(default)]
    pub deref_doc: String,
    #[serde(default)]
    pub getter_docs: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ItemEntry {
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub doc: String,
    #[serde(default, rename = "struct_doc")]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub variants: Vec<VariantEntry>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct FieldEntry {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub blank_before: bool,
    #[serde(default)]
    pub trailing_comment: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    #[serde(default)]
    pub payload: Option<String>,
    #[serde(default)]
    pub doc: Option<String>,
}

/// Pinned docs/attrs fingerprint (see `docs_fingerprint` in the parent module).
pub const TRANSACTION_DOCS_SHA256: &str =
    "96cabfa91c02ea7dcf6a8b686818a8ddfe08b0d03842aeb22028f8bccaf58f37";

fn docs_parts(profile: &TransactionProfile) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    super::doc_part(
        &mut parts,
        "tx:header_uses",
        Some(&profile.header_uses.join("\n")),
        &[],
    );
    super::doc_part(
        &mut parts,
        "tx:header_blank_after",
        Some(
            &profile
                .header_blank_after
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(","),
        ),
        &[],
    );
    super::doc_part(&mut parts, "tx:deref_doc", Some(&profile.deref_doc), &[]);
    for (k, v) in &profile.getter_docs {
        super::doc_part(&mut parts, &format!("tx:getter:{k}"), Some(v), &[]);
    }
    for item in &profile.items {
        super::doc_part(
            &mut parts,
            &format!("tx:{}:struct_doc", item.name),
            Some(&item.struct_doc),
            &item.struct_attrs,
        );
        super::doc_part(
            &mut parts,
            &format!("tx:{}:doc", item.name),
            Some(&item.doc),
            &item.attrs,
        );
        for (fname, f) in &item.fields {
            let combined = format!(
                "{}\0{}",
                f.doc.as_deref().unwrap_or(""),
                f.trailing_comment.as_deref().unwrap_or("")
            );
            super::doc_part(
                &mut parts,
                &format!("tx:{}.{}", item.name, fname),
                Some(&combined),
                &f.attrs,
            );
        }
        for v in &item.variants {
            super::doc_part(
                &mut parts,
                &format!("tx:{}.{}", item.name, v.variant),
                v.doc.as_deref(),
                &[],
            );
        }
    }
    parts
}

pub fn parse_transaction_profile(text: &str) -> Result<TransactionProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn doc_lines(out: &mut String, indent: &str, doc: &str) {
    for line in doc.lines() {
        if line.is_empty() {
            out.push_str(&format!("{indent}///\n"));
        } else {
            out.push_str(&format!("{indent}/// {line}\n"));
        }
    }
}

fn snake_case(name: &str) -> String {
    let mut s = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            s.push('_');
        }
        s.push(c.to_ascii_lowercase());
    }
    s
}

fn item<'a>(profile: &'a TransactionProfile, name: &str) -> Result<&'a ItemEntry, String> {
    profile
        .items
        .iter()
        .find(|it| it.name == name)
        .ok_or_else(|| format!("transaction profile: item {name} missing"))
}

/// Typed contract pins per member object (kind + requiredness for
/// every field), generated from the pinned teloxide IR.
/// Pinned profile field types for transaction partner items, generated from `teloxide-transaction-profile.json`.
pub const TRANSACTION_PROFILE_TY_PINS: &[(&str, &str, &str)] = &[
    (
        "TransactionPartnerFragment",
        "withdrawal_state",
        "Option<RevenueWithdrawalState>",
    ),
    (
        "TransactionPartnerUser",
        "kind",
        "TransactionPartnerUserKind",
    ),
    ("TransactionPartnerUser", "user", "User"),
    (
        "TransactionPartnerUserInvoicePayment",
        "affiliate",
        "Option<AffiliateInfo>",
    ),
    (
        "TransactionPartnerUserInvoicePayment",
        "invoice_payload",
        "Option<String>",
    ),
    (
        "TransactionPartnerUserInvoicePayment",
        "subscription_period",
        "Option<Seconds>",
    ),
    (
        "TransactionPartnerUserPaidMediaPayment",
        "affiliate",
        "Option<AffiliateInfo>",
    ),
    (
        "TransactionPartnerUserPaidMediaPayment",
        "paid_media",
        "Option<Vec<PaidMedia>>",
    ),
    (
        "TransactionPartnerUserPaidMediaPayment",
        "paid_media_payload",
        "Option<String>",
    ),
    ("TransactionPartnerUserGiftPurchase", "gift", "Option<Gift>"),
    (
        "TransactionPartnerUserPremiumPurchase",
        "premium_subscription_duration",
        "Option<u8>",
    ),
    ("TransactionPartnerChat", "chat", "Chat"),
    ("TransactionPartnerChat", "gift", "Option<Gift>"),
    ("AffiliateInfo", "affiliate_chat", "Option<Chat>"),
    ("AffiliateInfo", "affiliate_user", "Option<User>"),
    ("AffiliateInfo", "amount", "i32"),
    ("AffiliateInfo", "commission_per_mille", "u32"),
    ("AffiliateInfo", "nanostar_amount", "Option<i32>"),
    (
        "TransactionPartnerAffiliateProgram",
        "commission_per_mille",
        "u32",
    ),
    (
        "TransactionPartnerAffiliateProgram",
        "sponsor_user",
        "Option<User>",
    ),
    ("TransactionPartnerTelegramApi", "request_count", "u32"),
];

fn transaction_member_spec(
    type_name: &str,
) -> Option<&'static [(&'static str, &'static str, bool)]> {
    Some(match type_name {
        "AffiliateInfo" => &[
            ("affiliate_user", "ref:User", false),
            ("affiliate_chat", "ref:Chat", false),
            ("commission_per_mille", "int", true),
            ("amount", "int", true),
            ("nanostar_amount", "int", false),
        ],
        "TransactionPartnerAffiliateProgram" => &[
            ("type", "string", true),
            ("sponsor_user", "ref:User", false),
            ("commission_per_mille", "int", true),
        ],
        "TransactionPartnerChat" => &[
            ("type", "string", true),
            ("chat", "ref:Chat", true),
            ("gift", "ref:Gift", false),
        ],
        "TransactionPartnerFragment" => &[
            ("type", "string", true),
            ("withdrawal_state", "ref:RevenueWithdrawalState", false),
        ],
        "TransactionPartnerTelegramApi" => {
            &[("type", "string", true), ("request_count", "int", true)]
        }
        _ => return None,
    })
}

fn check_fields(
    contract: &Contract,
    type_name: &str,
    entry: &ItemEntry,
    omit: &[&str],
) -> Result<(), String> {
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == type_name)
        .ok_or_else(|| format!("contract has no object {type_name}"))?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err(format!(
            "{type_name} is not a struct object in the contract"
        ));
    };
    if let Some(spec) = transaction_member_spec(type_name) {
        super::pin_field_kinds(type_name, cfields, spec)?;
    }
    let want: std::collections::BTreeSet<&str> = cfields
        .iter()
        .filter(|f| !omit.contains(&f.name.as_str()))
        .map(|f| f.name.as_str())
        .collect();
    let got: std::collections::BTreeSet<&str> = entry.fields.keys().map(|s| s.as_str()).collect();
    if got != want {
        return Err(format!(
            "{type_name}: profile fields {got:?} != contract fields minus {omit:?} {want:?}"
        ));
    }
    let order_set: std::collections::BTreeSet<&str> =
        entry.field_order.iter().map(|s| s.as_str()).collect();
    if order_set != got || entry.field_order.len() != got.len() {
        return Err(format!(
            "{type_name}: field_order is not a permutation of fields"
        ));
    }
    for (fname, f) in &entry.fields {
        super::check_profile_ty(type_name, fname, &f.ty, TRANSACTION_PROFILE_TY_PINS)?;
    }
    Ok(())
}

const PARTNER_VARIANTS: [(&str, Option<&str>); 7] = [
    ("Fragment", Some("TransactionPartnerFragment")),
    ("User", Some("Box<TransactionPartnerUser>")),
    ("Chat", Some("Box<TransactionPartnerChat>")),
    (
        "AffiliateProgram",
        Some("TransactionPartnerAffiliateProgram"),
    ),
    ("TelegramAds", None),
    ("TelegramApi", Some("TransactionPartnerTelegramApi")),
    ("Other", None),
];

const KIND_VARIANTS: [(&str, Option<&str>); 5] = [
    (
        "InvoicePayment",
        Some("TransactionPartnerUserInvoicePayment"),
    ),
    (
        "PaidMediaPayment",
        Some("TransactionPartnerUserPaidMediaPayment"),
    ),
    ("GiftPurchase", Some("TransactionPartnerUserGiftPurchase")),
    (
        "PremiumPurchase",
        Some("TransactionPartnerUserPremiumPurchase"),
    ),
    ("BusinessAccountTransfer", None),
];

/// Getter order in teloxide's impl (differs from enum order).
const GETTER_ORDER: [&str; 4] = [
    "GiftPurchase",
    "InvoicePayment",
    "PaidMediaPayment",
    "PremiumPurchase",
];

fn validate(contract: &Contract, profile: &TransactionProfile) -> Result<(), String> {
    super::check_docs_fingerprint("transaction", &docs_parts(profile), TRANSACTION_DOCS_SHA256)?;
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("TransactionPartner: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "TransactionPartner: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    if profile.items.len() != 12 {
        return Err(format!(
            "TransactionPartner: expected 12 top-level items, got {}",
            profile.items.len()
        ));
    }
    // TransactionPartner enum pins.
    let tp = item(profile, "TransactionPartner")?;
    if !tp.attrs.iter().any(|a| a == "#[serde(tag = \"type\")]")
        || !tp
            .attrs
            .iter()
            .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err("TransactionPartner: missing tag/rename_all attrs (wire-critical)".into());
    }
    if tp.variants.len() != PARTNER_VARIANTS.len() {
        return Err("TransactionPartner: variant count != pinned 7".into());
    }
    for (v, (expect_name, expect_payload)) in tp.variants.iter().zip(PARTNER_VARIANTS.iter()) {
        if v.variant != *expect_name || v.payload.as_deref() != *expect_payload {
            return Err(format!(
                "TransactionPartner variant {}({:?}) != pinned {expect_name}({expect_payload:?})",
                v.variant, v.payload
            ));
        }
    }
    // Contract TaggedUnion agreement (set-wise on tag literals).
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "TransactionPartner")
        .ok_or_else(|| "contract has no object TransactionPartner".to_string())?;
    match &obj.kind {
        ObjectKind::TaggedUnion {
            tag_field,
            variants,
        } => {
            if tag_field != "type" {
                return Err(format!(
                    "TransactionPartner: contract tag_field {tag_field:?} != \"type\""
                ));
            }
            let contract_pairs: BTreeSet<(&str, &str)> = variants
                .iter()
                .map(|(l, t)| (l.as_str(), t.as_str()))
                .collect();
            let mut teloxide_pairs: BTreeSet<(String, String)> = BTreeSet::new();
            for v in &tp.variants {
                let type_name = match v.payload.as_deref() {
                    Some(p) => p
                        .strip_prefix("Box<")
                        .and_then(|s| s.strip_suffix('>'))
                        .unwrap_or(p)
                        .to_string(),
                    None => format!("TransactionPartner{}", v.variant),
                };
                teloxide_pairs.insert((snake_case(&v.variant), type_name));
            }
            let teloxide_refs: BTreeSet<(&str, &str)> = teloxide_pairs
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            if contract_pairs != teloxide_refs {
                return Err(format!(
                    "TransactionPartner: contract (literal,type) pairs {contract_pairs:?} != teloxide {teloxide_refs:?}"
                ));
            }
        }
        other => {
            return Err(format!(
                "TransactionPartner: expected contract TaggedUnion, got {other:?}"
            ));
        }
    }
    // Standalone partner structs: contract fields minus type const.
    for name in [
        "TransactionPartnerFragment",
        "TransactionPartnerChat",
        "TransactionPartnerAffiliateProgram",
        "TransactionPartnerTelegramApi",
    ] {
        check_fields(contract, name, item(profile, name)?, &["type"])?;
    }
    check_fields(
        contract,
        "AffiliateInfo",
        item(profile, "AffiliateInfo")?,
        &[],
    )?;
    // User wrapper + kind.
    let user_item = item(profile, "TransactionPartnerUser")?;
    if user_item.field_order != ["user", "kind"] {
        return Err(format!(
            "TransactionPartnerUser: field order {:?} != [user, kind]",
            user_item.field_order
        ));
    }
    let kind_f = user_item
        .fields
        .get("kind")
        .ok_or_else(|| "TransactionPartnerUser: no kind field".to_string())?;
    if kind_f.ty != "TransactionPartnerUserKind" || kind_f.attrs != ["#[serde(flatten)]"] {
        return Err(
            "TransactionPartnerUser.kind: must be flattened TransactionPartnerUserKind (wire-critical)"
                .into(),
        );
    }
    if user_item.fields["user"].ty != "User" {
        return Err("TransactionPartnerUser.user: type pinned to User".into());
    }
    let kind_enum = item(profile, "TransactionPartnerUserKind")?;
    if !kind_enum
        .attrs
        .iter()
        .any(|a| a == "#[serde(tag = \"transaction_type\", rename_all = \"snake_case\")]")
    {
        return Err("TransactionPartnerUserKind: missing tag attr (wire-critical)".into());
    }
    if kind_enum.variants.len() != KIND_VARIANTS.len() {
        return Err("TransactionPartnerUserKind: variant count != pinned 5".into());
    }
    for (v, (expect_name, expect_payload)) in kind_enum.variants.iter().zip(KIND_VARIANTS.iter()) {
        if v.variant != *expect_name || v.payload.as_deref() != *expect_payload {
            return Err(format!(
                "TransactionPartnerUserKind variant {}({:?}) != pinned {expect_name}({expect_payload:?})",
                v.variant, v.payload
            ));
        }
    }
    // Member fields partition contract TransactionPartnerUser fields
    // minus type/transaction_type/user.
    {
        let obj2 = contract
            .objects
            .iter()
            .find(|o| o.name == "TransactionPartnerUser")
            .ok_or_else(|| "contract has no object TransactionPartnerUser".to_string())?;
        let ObjectKind::Struct(cfields) = &obj2.kind else {
            return Err("TransactionPartnerUser is not a struct object in the contract".into());
        };
        super::pin_field_kinds(
            "TransactionPartnerUser",
            cfields,
            &[
                ("type", "string", true),
                ("transaction_type", "string", true),
                ("user", "ref:User", true),
                ("affiliate", "ref:AffiliateInfo", false),
                ("invoice_payload", "string", false),
                ("subscription_period", "int", false),
                ("paid_media", "array:ref:PaidMedia", false),
                ("paid_media_payload", "string", false),
                ("gift", "ref:Gift", false),
                ("premium_subscription_duration", "int", false),
            ],
        )?;
        super::pin_string_one_of(
            "TransactionPartnerUser",
            cfields,
            "transaction_type",
            &[
                "invoice_payment",
                "paid_media_payment",
                "gift_purchase",
                "premium_purchase",
                "business_account_transfer",
            ],
        )?;
        super::pin_unbounded(
            "TransactionPartnerUser",
            cfields,
            &["subscription_period", "premium_subscription_duration"],
        )?;
        let want: BTreeSet<&str> = cfields
            .iter()
            .filter(|f| !matches!(f.name.as_str(), "type" | "transaction_type" | "user"))
            .map(|f| f.name.as_str())
            .collect();
        let mut got: BTreeSet<&str> = BTreeSet::new();
        // Per-member field lists pinned (only `affiliate` overlaps).
        let expect_members: [(&str, &[&str]); 4] = [
            (
                "TransactionPartnerUserInvoicePayment",
                &["affiliate", "invoice_payload", "subscription_period"],
            ),
            (
                "TransactionPartnerUserPaidMediaPayment",
                &["affiliate", "paid_media", "paid_media_payload"],
            ),
            ("TransactionPartnerUserGiftPurchase", &["gift"]),
            (
                "TransactionPartnerUserPremiumPurchase",
                &["premium_subscription_duration"],
            ),
        ];
        for (member, expect_fields) in &expect_members {
            let e = item(profile, member)?;
            for (fname, f) in &e.fields {
                super::check_profile_ty(member, fname, &f.ty, TRANSACTION_PROFILE_TY_PINS)?;
            }
            if e.field_order.iter().map(|s| s.as_str()).collect::<Vec<_>>() != *expect_fields {
                return Err(format!(
                    "TransactionPartnerUser: {member} fields {:?} != pinned {expect_fields:?}",
                    e.field_order
                ));
            }
        }
        // affiliate types must agree across the two members carrying it.
        {
            let a = &item(profile, "TransactionPartnerUserInvoicePayment")?.fields["affiliate"].ty;
            let b =
                &item(profile, "TransactionPartnerUserPaidMediaPayment")?.fields["affiliate"].ty;
            if a != b {
                return Err(format!(
                    "TransactionPartnerUser: affiliate types differ ({a:?} vs {b:?})"
                ));
            }
        }
        for member in [
            "TransactionPartnerUserInvoicePayment",
            "TransactionPartnerUserPaidMediaPayment",
            "TransactionPartnerUserGiftPurchase",
            "TransactionPartnerUserPremiumPurchase",
        ] {
            let e = item(profile, member)?;
            // Member field sets may overlap (e.g. affiliate in two
            // members): union semantics against the flat contract.
            for f in e.field_order.iter() {
                got.insert(f.as_str());
            }
            let keys: BTreeSet<&str> = e.fields.keys().map(|s| s.as_str()).collect();
            if keys
                != e.field_order
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<BTreeSet<_>>()
            {
                return Err(format!("{member}: fields keys != field_order set"));
            }
        }
        if got != want {
            return Err(format!(
                "TransactionPartnerUser kind members fields {got:?} != contract minus type/transaction_type/user {want:?}"
            ));
        }
    }
    // Getter docs present for all pinned getters.
    for var in GETTER_ORDER {
        let snake = snake_case(var);
        for suffix in ["", "_ref"] {
            let method = format!("{snake}{suffix}");
            if !profile.getter_docs.contains_key(&method) {
                return Err(format!(
                    "TransactionPartnerUserKind: getter doc for {method} missing"
                ));
            }
        }
    }
    Ok(())
}

fn emit_struct(out: &mut String, entry: &ItemEntry) {
    doc_lines(out, "", &entry.struct_doc);
    for a in &entry.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!("pub struct {} {{\n", entry.name));
    for (i, fname) in entry.field_order.iter().enumerate() {
        let f = &entry.fields[fname];
        if i > 0 && f.blank_before {
            out.push('\n');
        }
        if let Some(doc) = &f.doc {
            doc_lines(out, "    ", doc);
        }
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        let trailing = f
            .trailing_comment
            .as_ref()
            .map(|c| format!(" // {c}"))
            .unwrap_or_default();
        out.push_str(&format!("    pub {fname}: {},{}\n", f.ty, trailing));
    }
    out.push_str("}\n");
}

pub fn generate_transaction_file(
    contract: &Contract,
    profile: &TransactionProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    let mut out = String::new();
    for (i, line) in profile.header_uses.iter().enumerate() {
        out.push_str(line);
        out.push('\n');
        if profile.header_blank_after.contains(&i) {
            out.push('\n');
        }
    }
    out.push('\n');

    for entry in &profile.items {
        match entry.kind.as_str() {
            "enum" => {
                doc_lines(&mut out, "", &entry.doc);
                for a in &entry.attrs {
                    out.push_str(&format!("{a}\n"));
                }
                out.push_str(&format!("pub enum {} {{\n", entry.name));
                for v in &entry.variants {
                    if let Some(doc) = &v.doc {
                        doc_lines(&mut out, "    ", doc);
                    }
                    match &v.payload {
                        Some(p) => out.push_str(&format!("    {}({}),\n", v.variant, p)),
                        None => out.push_str(&format!("    {},\n", v.variant)),
                    }
                }
                out.push_str("}\n\n");
            }
            "struct" => {
                emit_struct(&mut out, entry);
                out.push('\n');
                // Deref + Kind getters go right after the last kind member struct.
                if entry.name == "TransactionPartnerUserPremiumPurchase" {
                    doc_lines(&mut out, "", &profile.deref_doc);
                    out.push_str("impl Deref for TransactionPartnerUser {\n    type Target = TransactionPartnerUserKind;\n\n    fn deref(&self) -> &Self::Target {\n        &self.kind\n    }\n}\n\n");
                    out.push_str("impl TransactionPartnerUserKind {\n");
                    let mut first = true;
                    for var in GETTER_ORDER {
                        let snake = snake_case(var);
                        let payload_type = format!("TransactionPartnerUser{var}");
                        if !first {
                            out.push('\n');
                        }
                        first = false;
                        if let Some(doc) = profile.getter_docs.get(&format!("{snake}_ref")) {
                            doc_lines(&mut out, "    ", doc);
                        }
                        out.push_str(&format!(
                            "    pub fn {snake}_ref(&self) -> Option<&{payload_type}> {{\n        match self {{\n            TransactionPartnerUserKind::{var}(t) => Some(t),\n            _ => None,\n        }}\n    }}\n"
                        ));
                    }
                    for var in GETTER_ORDER {
                        let snake = snake_case(var);
                        let payload_type = format!("TransactionPartnerUser{var}");
                        out.push('\n');
                        if let Some(doc) = profile.getter_docs.get(&snake) {
                            doc_lines(&mut out, "    ", doc);
                        }
                        out.push_str(&format!(
                            "    pub fn {snake}(&self) -> Option<{payload_type}> {{\n        match self {{\n            TransactionPartnerUserKind::{var}(t) => Some(t.clone()),\n            _ => None,\n        }}\n    }}\n"
                        ));
                    }
                    out.push_str("}\n\n");
                }
            }
            other => return Err(format!("unknown item kind {other}")),
        }
    }

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
