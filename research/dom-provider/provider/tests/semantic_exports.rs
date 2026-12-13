//! Export parity: facts must survive into every public exporter
//! (summary JSON and custom2), including diagnostics with owner.

use tba_parser::get;

fn mini_html() -> String {
    r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#thing">Thing</a></h4>
<p>A thing.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>type</td><td>String</td><td>Type of the <a href="#media">media</a>, must be one of “photo” or “video”. See <strong>docs</strong>. If X is specified, defaults to “photo”.</td></tr></tbody></table>"##
        .to_string()
}

#[test]
fn summary_export_carries_diagnostics_with_owner() {
    struct TempGuard(std::path::PathBuf);
    impl Drop for TempGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("target/test-tmp/exp-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let _guard = TempGuard(dir.clone());
    let html_path = dir.join("in.html");
    let out_path = dir.join("out.json");
    std::fs::write(&html_path, mini_html()).unwrap();
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_tba-parser"))
        .arg(&html_path)
        .arg(&out_path)
        .status()
        .unwrap();
    assert!(status.success());
    let summary: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    let diags = summary["diagnostics"].as_array().expect("diagnostics exported");
    assert!(
        diags.iter().any(|d| d["kind"] == "unresolved-conditional"
            && d["field"] == "type"
            && d["owner"] == "Thing"),
        "diagnostics with owner: {diags:?}"
    );
    // md/links and enum facts survive the summary exporter (I8).
    let field = &summary["objects"][0]["data"]["fields"][0];
    assert_eq!(field["type"]["one_of"], serde_json::json!(["photo", "video"]));
    assert!(
        field["description_md"].as_str().is_some_and(|md| md.contains("[media]") && md.contains("**docs**")),
        "description_md in summary: {field}"
    );
    assert!(
        field["links"].as_array().is_some_and(|links| links
            .iter()
            .any(|l| l["text"] == "media" && l["href"].as_str().is_some_and(|h| h.ends_with("#media")))),
        "links in summary: {field}"
    );
}

#[test]
fn custom2_export_carries_diagnostics_and_const() {
    let parsed = get(&mini_html()).unwrap();
    let schema = tba_parser::custom2::generate(parsed);
    let value = serde_json::to_value(&schema).unwrap();
    let diags = value["diagnostics"].as_array().expect("custom2 diagnostics");
    assert!(diags.iter().any(|d| d["kind"] == "unresolved-conditional" && d["owner"] == "Thing"));
    assert_eq!(value["objects"][0]["properties"][0]["type_info"]["default"], serde_json::Value::Null, "conditional default must stay unstructured in custom2");
    let fields = value["objects"][0]["properties"].as_array().unwrap();
    let ty = &fields[0]["type_info"];
    assert_eq!(ty["enumeration"], serde_json::json!(["photo", "video"]));
    let fields = value["objects"][0]["properties"].as_array().unwrap();
    assert!(
        fields[0]["description_md"].as_str().is_some_and(|md| md.contains("[media]")),
        "description_md in custom2: {fields:?}"
    );
    assert!(
        fields[0]["links"].as_array().is_some_and(|links| links
            .iter()
            .any(|l| l[0] == "media" && l[1].as_str().is_some_and(|h| h.ends_with("#media")))),
        "links in custom2: {fields:?}"
    );
}
