// SPDX-License-Identifier: MIT
use std::path::PathBuf;
use std::process::Command;

fn run_codegen(input: &str, out: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tba-codegen"))
        .args(["--input", input, "--out", &out.to_string_lossy()])
        .output()
        .expect("run tba-codegen")
}

#[test]
fn codegen_emits_deterministic_sdk_and_rejects_dangling_refs() {
    let dir: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/test-tmp/codegen-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("mini-ir.json");
    std::fs::write(
        &input,
        r#"{"version":"0-test","methods":[{"name":"getMe","return_type":{"kind":"reference","name":"User"},"args":[]}],
        "objects":[{"name":"User","data":{"kind":"fields","fields":[
          {"name":"id","required":true,"type":{"kind":"integer"}},
          {"name":"first_name","required":true,"type":{"kind":"string"}}
        ]}}]}"#,
    )
    .unwrap();
    let out1 = dir.join("out1");
    let out2 = dir.join("out2");
    let o1 = run_codegen(&input.to_string_lossy(), &out1);
    assert!(
        o1.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&o1.stderr)
    );
    let o2 = run_codegen(&input.to_string_lossy(), &out2);
    assert!(o2.status.success());
    let lib1 = std::fs::read_to_string(out1.join("lib.rs")).unwrap();
    let lib2 = std::fs::read_to_string(out2.join("lib.rs")).unwrap();
    assert_eq!(lib1, lib2, "generation must be deterministic");
    assert!(lib1.contains("pub struct User"), "{lib1}");
    assert!(lib1.contains("pub struct GetMe"), "{lib1}");
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out1.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["api_version"], "0-test");
    assert_eq!(report["objects"], 1);

    // Dangling reference must fail closed (exit 2), never emit a broken SDK silently.
    let bad = dir.join("bad-ir.json");
    std::fs::write(
        &bad,
        r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
          {"name":"b","required":true,"type":{"kind":"reference","name":"Missing"}}
        ]}}]}"#,
    )
    .unwrap();
    let ob = run_codegen(&bad.to_string_lossy(), &dir.join("out-bad"));
    assert_eq!(
        ob.status.code(),
        Some(2),
        "stderr: {}",
        String::from_utf8_lossy(&ob.stderr)
    );
    assert!(String::from_utf8_lossy(&ob.stderr).contains("Missing"));
}
