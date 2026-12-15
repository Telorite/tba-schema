// SPDX-License-Identifier: MIT
//! Requester trait and forward-macro generators, ported from
//! teloxide's `codegen_requester_methods` / `codegen_requester_forward`.
//! The two generators share prefix computation; the forward variant
//! additionally forces `business_connection_id`'s generic to `BCI`
//! (teloxide quirk, preserved for byte-identity).

use indexmap::IndexMap;
use itertools::Itertools;

use super::{
    Convert, Schema, Type, add_hidden_preamble, convert_for, min_prefix, reformat, to_uppercase,
};

#[allow(clippy::format_collect)]
fn method_parts(m: &super::Method, force_bci: bool) -> (String, String, String) {
    let mut convert_params = m
        .params
        .iter()
        .filter(|p| !matches!(p.ty, Type::Option(_)))
        .map(|p| (&p.name, convert_for(&p.ty)))
        .filter(|(_, c)| !matches!(c, Convert::Id(_)))
        .map(|(name, _)| &**name)
        .collect::<Vec<_>>();

    convert_params.sort_unstable();

    let mut prefixes: IndexMap<_, _> = convert_params
        .iter()
        .copied()
        // Workaround to output the last type as the first letter
        .chain(["\0"])
        .tuple_windows()
        .map(|(l, r)| (l, min_prefix(l, r)))
        .collect();

    if force_bci && prefixes.contains_key("business_connection_id") {
        prefixes["business_connection_id"] = "BCI";
    }
    let prefixes = prefixes;

    let args = m
        .params
        .iter()
        .filter(|p| !matches!(p.ty, Type::Option(_)))
        .map(|p| match prefixes.get(&*p.name) {
            Some(prefix) => format!("{}: {}", p.name, to_uppercase(prefix)),
            None => format!("{}: {}", p.name, p.ty),
        })
        .join(", ");

    let generics = m
        .params
        .iter()
        .flat_map(|p| prefixes.get(&*p.name))
        .copied()
        .map(to_uppercase)
        .join(", ");
    let where_clause = m
        .params
        .iter()
        .filter(|p| !matches!(p.ty, Type::Option(_)))
        .flat_map(|p| match convert_for(&p.ty) {
            Convert::Id(_) => None,
            Convert::Into(ty) => Some(format!(
                "{}: Into<{}>",
                to_uppercase(prefixes[&*p.name]),
                ty
            )),
            Convert::Collect(ty) => Some(format!(
                "{}: IntoIterator<Item = {}>",
                to_uppercase(prefixes[&*p.name]),
                ty
            )),
        })
        .join(",\n        ");

    let generics = if generics.is_empty() {
        String::from("")
    } else {
        format!("<{generics}>")
    };

    let where_clause = if where_clause.is_empty() {
        String::from("")
    } else {
        format!(" where {where_clause}")
    };

    (args, generics, where_clause)
}

/// Generate `src/requests/requester.rs` with the `requester_methods`
/// block replaced (post-rustfmt contents).
#[allow(clippy::format_collect)]
pub fn generate_requester_methods_contents(
    schema: &Schema,
    existing_requester_rs: &str,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> String {
    let methods = schema
        .methods
        .iter()
        .map(|m| {
            let (args, generics, where_clause) = method_parts(m, false);
            format!(
                "
type {Method}: Request<Payload = {Method}, Err = Self::Err>;

/// For Telegram documentation see [`{Method}`].
fn {method} {generics} (&self, {args}) -> Self::{Method}{where_clause};
            ",
                Method = m.names.1,
                method = m.names.2,
            )
        })
        .collect::<String>();

    reformat(
        super::replace_block_in_text(
            existing_requester_rs,
            "requester_methods",
            &add_hidden_preamble("codegen_requester_methods", methods),
        ),
        rustfmt,
        rustfmt_toml,
    )
}

/// Generate `src/local_macros.rs` with the
/// `requester_forward_at_method` block replaced (post-rustfmt).
#[allow(clippy::format_collect)]
pub fn generate_requester_forward_contents(
    schema: &Schema,
    existing_local_macros_rs: &str,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> String {
    let contents = schema
        .methods
        .iter()
        .map(|m| {
            let (args, generics, where_clause) = method_parts(m, true);
            format!(
                "
    (@method {method} $body:ident $ty:ident) => {{
        type {Method} = $ty![{Method}];

        fn {method}{generics}(&self, {args}) -> Self::{Method}{where_clause} {{
            let this = self;
            $body!({method} this ({args}))
        }}
    }};",
                Method = m.names.1,
                method = m.names.2,
            )
        })
        .collect::<String>();

    reformat(
        super::replace_block_in_text(
            existing_local_macros_rs,
            "requester_forward_at_method",
            &add_hidden_preamble("codegen_requester_forward", contents),
        ),
        rustfmt,
        rustfmt_toml,
    )
}
