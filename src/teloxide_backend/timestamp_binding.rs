// SPDX-License-Identifier: MIT

//! Rust binding projection for generated Unix-second timestamp types.
//! Preserve token spans so comments, docs and literal payloads stay unchanged.

use std::{ops::Range, str::FromStr};

use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};

fn ident(token: &TokenTree, value: &str) -> bool {
    matches!(token, TokenTree::Ident(id) if id == value)
}

fn punct(token: &TokenTree, value: char) -> bool {
    matches!(token, TokenTree::Punct(p) if p.as_char() == value)
}

fn timestamp_group(group: &Group) -> bool {
    if group.delimiter() != Delimiter::Brace {
        return false;
    }
    let tokens: Vec<_> = group.stream().into_iter().collect();
    matches!(tokens.as_slice(), [name, comma, utc] if ident(name, "DateTime") && punct(comma, ',') && ident(utc, "Utc"))
}

fn collect(stream: TokenStream, changes: &mut Vec<(Range<usize>, &'static str)>) {
    let tokens: Vec<_> = stream.into_iter().collect();
    let mut i = 0;
    while i < tokens.len() {
        let start = tokens[i].span().byte_range().start;
        match &tokens[i..] {
            [name, a, b, TokenTree::Group(group), ..]
                if ident(name, "chrono")
                    && punct(a, ':')
                    && punct(b, ':')
                    && timestamp_group(group) =>
            {
                changes.push((start..group.span().byte_range().end, "jiff::Timestamp"));
                i += 4;
            }
            [ty, a, utc, b, ..]
                if ident(ty, "DateTime") && punct(a, '<') && ident(utc, "Utc") && punct(b, '>') =>
            {
                changes.push((start..b.span().byte_range().end, "Timestamp"));
                i += 4;
            }
            [TokenTree::Group(group), ..] => {
                collect(group.stream(), changes);
                i += 1;
            }
            _ => i += 1,
        }
    }
}

pub(super) fn project(source: &str) -> Result<Option<String>, String> {
    if !source.contains("DateTime") {
        return Ok(None);
    }
    let stream = TokenStream::from_str(source).map_err(|err| err.to_string())?;
    let mut changes = vec![];
    collect(stream, &mut changes);
    if changes.is_empty() {
        return Ok(None);
    }
    let mut output = source.to_owned();
    for (range, value) in changes.into_iter().rev() {
        if range.is_empty() || output.get(range.clone()).is_none() {
            return Err("missing timestamp projection token span".into());
        }
        output.replace_range(range, value);
    }
    Ok(Some(output))
}

#[cfg(test)]
mod tests {
    use super::project;

    #[test]
    fn projects_typed_tokens_in_structs_and_macros_but_not_docs_or_literals() {
        let input = r#"
use chrono::{DateTime, Utc};
/// Event «α»: `DateTime<Utc>`
impl_payload! { event: Option<DateTime<Utc>> }
struct Wrapper { date: DateTime<Utc>, other: DateTime<OtherZone> }
const JSON: &str = "use chrono::{DateTime, Utc}; DateTime<Utc>";
"#;
        let projected = project(input).unwrap().unwrap();
        assert!(projected.contains("use jiff::Timestamp;"));
        assert!(projected.contains("event: Option<Timestamp>"));
        assert!(projected.contains("date: Timestamp, other: DateTime<OtherZone>"));
        assert!(projected.contains("«α»: `DateTime<Utc>`"));
        assert!(projected.contains(r#""use chrono::{DateTime, Utc}; DateTime<Utc>""#));
        assert!(project(&projected).unwrap().is_none());
    }
}
