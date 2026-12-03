// SPDX-License-Identifier: MIT
// First-party projection harness for the pinned parser's public API.
use tg_bot_api::{get, MethodArgs, ObjectData, Parsed, Type};

fn type_summary(ty: &Type) -> serde_json::Value {
    use serde_json::json;
    match ty {
        Type::Integer {
            default,
            min,
            max,
            one_of,
        } => json!({
            "kind": "integer",
            "default": default,
            "min": min,
            "max": max,
            "one_of": one_of
        }),
        Type::String {
            default,
            min_len,
            max_len,
            one_of,
        } => json!({
            "kind": "string",
            "default": default,
            "min_len": min_len,
            "max_len": max_len,
            "one_of": one_of
        }),
        Type::Bool { default } => json!({"kind": "bool", "default": default}),
        Type::Float => json!({"kind": "float"}),
        Type::Or(types) => {
            json!({"kind": "or", "items": types.iter().map(type_summary).collect::<Vec<_>>()})
        }
        Type::Array(inner) => json!({"kind": "array", "items": type_summary(inner)}),
        Type::Object(name) => json!({"kind": "reference", "name": name}),
    }
}

fn parsed_summary(parsed: &Parsed) -> serde_json::Value {
    use serde_json::json;
    let methods = parsed
        .methods
        .iter()
        .map(|method| {
            let args: Vec<_> = match &method.args {
                MethodArgs::No => vec![],
                MethodArgs::Yes(args) | MethodArgs::WithMultipart(args) => args
                    .iter()
                    .map(|arg| {
                        json!({
                            "name": arg.name,
                            "type": type_summary(&arg.kind),
                            "required": arg.required,
                            "description": arg.description
                        })
                    })
                    .collect(),
            };
            json!({
                "name": method.name,
                "return_type": type_summary(&method.return_type),
                "description": method.description,
                "args": args
            })
        })
        .collect::<Vec<_>>();
    let objects = parsed
        .objects
        .iter()
        .map(|object| {
            let data = match &object.data {
                ObjectData::Fields(fields) => json!({
                    "kind": "fields",
                    "fields": fields.iter().map(|field| json!({
                        "name": field.name,
                        "type": type_summary(&field.kind),
                        "required": field.required,
                        "description": field.description
                    })).collect::<Vec<_>>()
                }),
                ObjectData::Elements(items) => json!({
                    "kind": "elements",
                    "items": items.iter().map(type_summary).collect::<Vec<_>>()
                }),
                ObjectData::Unknown => json!({"kind": "unknown"}),
            };
            json!({
                "name": object.name,
                "description": object.description,
                "data": data
            })
        })
        .collect::<Vec<_>>();
    json!({
        "version": parsed.version.to_string(),
        "recent_changes": parsed.recent_changes.to_string(),
        "methods": methods,
        "objects": objects
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let input = args
        .next()
        .ok_or("usage: p0_local_html <html> [output.json]")?;
    let output = args.next().unwrap_or_else(|| "summary.json".to_owned());
    let html = std::fs::read_to_string(input)?;
    let parsed = get(&html)?;
    std::fs::write(output, serde_json::to_vec_pretty(&parsed_summary(&parsed))?)?;
    Ok(())
}
