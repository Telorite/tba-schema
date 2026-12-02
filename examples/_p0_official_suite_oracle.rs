use jsonschema::{Draft, Resource};
use serde_json::{Value, json};
use std::io::{self, BufRead};

fn run(request: Value) -> Result<Value, String> {
    let schema = request.get("schema").ok_or("missing schema")?;
    let tests = request
        .get("tests")
        .and_then(Value::as_array)
        .ok_or("missing tests array")?;
    let mut options = jsonschema::options()
        .with_draft(Draft::Draft7)
        .should_validate_formats(false);
    if let Some(external) = request.get("externalSchemas").and_then(Value::as_object) {
        for (uri, source) in external {
            let mut resource = source.clone();
            if let Some(object) = resource.as_object_mut() {
                object
                    .entry("$schema")
                    .or_insert_with(|| json!("http://json-schema.org/draft-07/schema#"));
            }
            let resource = Resource::from_contents(resource).map_err(|error| error.to_string())?;
            options = options.with_resource(uri.clone(), resource);
        }
    }
    let validator = options.build(schema).map_err(|error| error.to_string())?;
    let results = tests
        .iter()
        .map(|test| {
            test.get("data")
                .map(|data| validator.is_valid(data))
                .ok_or_else(|| "test missing data".to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"results": results}))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for line in io::stdin().lock().lines() {
        let output = match line {
            Ok(line) => match serde_json::from_str::<Value>(&line) {
                Ok(request) => match run(request) {
                    Ok(result) => result,
                    Err(error) => json!({"error": error}),
                },
                Err(error) => json!({"error": error.to_string()}),
            },
            Err(error) => json!({"error": error.to_string()}),
        };
        println!("{}", output);
    }
    Ok(())
}
