// SPDX-License-Identifier: MIT
use std::path::PathBuf;
use std::process::Command;

fn run_codegen_strict(input: &str, out: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tba-codegen"))
        .args([
            "--strict",
            "--input",
            input,
            "--out",
            &out.to_string_lossy(),
        ])
        .output()
        .expect("run tba-codegen --strict")
}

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

#[test]
fn codegen_accepts_pinned_documented_ir_unchanged() {
    // Regression pin: the strict schema must accept the real,
    // untrimmed Bot API 10.5.0 documented IR committed in this repo
    // (top-level `recent_changes` + `diagnostics` envelope included),
    // twice, byte-identically (lib.rs and report.json).
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let input = manifest.join("research/p0/cpp/documented-ir.json");
    assert!(input.is_file(), "pinned IR missing at {}", input.display());
    let dir = manifest.join(format!(
        "target/test-tmp/codegen-real-ir-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let out1 = dir.join("out1");
    let out2 = dir.join("out2");
    for out in [&out1, &out2] {
        let o = run_codegen(&input.to_string_lossy(), out);
        assert!(
            o.status.success(),
            "real IR rejected, stderr: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    let lib1 = std::fs::read_to_string(out1.join("lib.rs")).unwrap();
    let lib2 = std::fs::read_to_string(out2.join("lib.rs")).unwrap();
    assert_eq!(lib1, lib2, "real-IR generation must be deterministic");
    assert_eq!(
        std::fs::read_to_string(out1.join("report.json")).unwrap(),
        std::fs::read_to_string(out2.join("report.json")).unwrap(),
        "real-IR report must be deterministic"
    );
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out1.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["api_version"], "10.5.0");
    assert_eq!(report["recent_changes"], "2026-11-22");
    assert_eq!(report["objects"], 426);
    assert_eq!(report["methods"], 194);
    assert_eq!(report["input_diagnostics"].as_array().unwrap().len(), 29);
    assert_eq!(
        report["input_diagnostics"][0]["kind"],
        "facts-on-unsupported-type"
    );
    assert_eq!(report["input_diagnostics"][0]["owner"], "WebhookInfo");
    assert_eq!(report["input_diagnostics"][0]["field"], "allowed_updates");
    assert_eq!(
        report["input_diagnostics"][0]["message"],
        "semantic facts present but no supported type branch carries them; kept as prose"
    );
    // The pinned IR is coherence-clean: the strict cross-field checks
    // must not diagnose-and-drop anything from it. Forbidden
    // substrings cover every coherence diagnostic family (integer
    // and string bounds, one_of/const/default drops, wrong-slot).
    let forbidden = [
        "outside length bounds",
        "outside bounds",
        "bounds min",
        "length bounds",
        "negative min_len",
        "negative max_len",
        "not carried on",
        "contradicts const",
        "not in one_of set",
        "is not in one_of set",
    ];
    for d in report["diagnostics"].as_array().unwrap() {
        let d = d.as_str().unwrap();
        for f in forbidden {
            assert!(!d.contains(f), "pinned IR coherence diagnostic ({f}): {d}");
        }
    }
    // Representative payloads from the acceptance set are generated.
    for needle in [
        "pub struct GetMe",
        "pub struct SendMessage",
        "pub struct SendPhoto",
        "pub struct GetGameHighScores",
        "pub struct EditMessageText",
    ] {
        assert!(lib1.contains(needle), "missing {needle}");
    }
    // True-cell returns lower to the literal True type, not bool.
    assert!(
        lib1.contains("pub type SetMySettingsReturn = True;"),
        "True return lowered"
    );
    assert!(lib1.contains("pub struct True;"), "True type definition");
}

#[test]
fn strict_mode_rejects_incoherent_ir_that_research_lowering_accepts() {
    let dir: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/test-tmp/codegen-strict-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("incoherent.json");
    std::fs::write(
        &bad,
        r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
          {"name":"x","required":false,"type":{"kind":"integer","one_of":[1,2],"default":999}}
        ]}}]}"#,
    )
    .unwrap();
    // Research lowering: succeeds with a diagnostic.
    let o = run_codegen(&bad.to_string_lossy(), &dir.join("research-out"));
    assert!(
        o.status.success(),
        "research: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    // Strict gate: exit 2, no output contract accepted.
    let o = run_codegen_strict(&bad.to_string_lossy(), &dir.join("strict-out"));
    assert_eq!(
        o.status.code(),
        Some(2),
        "stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("strict:"),
        "stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    // Clean IR passes strict.
    let good = dir.join("clean.json");
    std::fs::write(
        &good,
        r#"{"version":"0","methods":[{"name":"getMe","return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#,
    )
    .unwrap();
    let o = run_codegen_strict(&good.to_string_lossy(), &dir.join("clean-out"));
    assert!(
        o.status.success(),
        "strict clean: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    // Emit-level loss (level 3): InputFile as a real struct is
    // contract-clean but not lowered by the backend enum — strict
    // must fail after emit, before writing, with exit 2.
    let emit_loss = dir.join("emit-loss.json");
    std::fs::write(
        &emit_loss,
        r#"{"version":"0","methods":[],"objects":[{"name":"InputFile","data":{"kind":"fields","fields":[
          {"name":"id","required":true,"type":{"kind":"string"}}
        ]}}]}"#,
    )
    .unwrap();
    let o = run_codegen(&emit_loss.to_string_lossy(), &dir.join("emit-research-out"));
    assert!(
        o.status.success(),
        "research: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    let strict_out = dir.join("emit-strict-out");
    let o = run_codegen_strict(&emit_loss.to_string_lossy(), &strict_out);
    assert_eq!(
        o.status.code(),
        Some(2),
        "stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("strict emit diagnostic"),
        "stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        !strict_out.join("lib.rs").exists(),
        "strict must not write output"
    );
}

#[test]
fn cli_accepts_teloxide_ir_format() {
    let dir: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/test-tmp/codegen-teloxide-fmt-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("teloxide-ir.json");
    std::fs::write(
        &input,
        r#"{"format":"tba-dom-ir/1","source":{"api_version":"10.5.0","html_sha256":"abc123","provider_ref":"test@1","recent_changes":{"year":2026,"month":11,"day":22}},"counts":{"methods":1,"objects":1},
        "methods":[{"name":"getMe","description":"d","description_md":"d","docs_link":"https://core.telegram.org/bots/api#getme","links":[],"return_type":{"kind":"reference","name":"User"},"multipart":false,"args":[]}],
        "objects":[{"name":"User","description":"d","description_md":"d","docs_link":"","links":[],"kind":"fields","fields":[{"name":"id","required":true,"description":"","description_md":"","links":[],"type":{"kind":"integer","default":null,"min":null,"max":null,"one_of":[]}}],"elements":[]}]}"#,
    )
    .unwrap();
    let out = dir.join("out");
    let o = run_codegen(&input.to_string_lossy(), &out);
    assert!(
        o.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["ir_format"], "tba-dom-ir/1");
    assert_eq!(report["source_html_sha256"], "abc123");
    assert_eq!(report["source_provider_ref"], "test@1");
    assert_eq!(report["recent_changes"], "2026-11-22");
    assert_eq!(report["api_version"], "10.5.0");
}

#[test]
fn generated_sdk_compiles_on_full_pinned_ir() {
    // Acceptance: generation alone is not evidence — the generated
    // crate for the full pinned IR must compile standalone.
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let input = manifest.join("research/p0/cpp/documented-ir.json");
    let dir = manifest.join(format!(
        "target/test-tmp/codegen-sdk-compile-{}",
        std::process::id()
    ));
    let generated = dir.join("generated");
    let o = run_codegen(&input.to_string_lossy(), &generated);
    assert!(
        o.status.success(),
        "codegen: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    let sdk = dir.join("sdk");
    let src = sdk.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::copy(generated.join("lib.rs"), src.join("lib.rs")).unwrap();
    std::fs::write(
        sdk.join("Cargo.toml"),
        "[package]\nname = \"tba-generated-sdk\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dependencies]\nserde = { version = \"=1.0.228\", features = [\"derive\"] }\nserde_json = \"=1.0.145\"\n\n[workspace]\n",
    )
    .unwrap();
    let target_dir = dir.join("sdk-target");
    let output = Command::new("cargo")
        .args(["check", "--offline", "--manifest-path"])
        .arg(sdk.join("Cargo.toml"))
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("TMPDIR", &target_dir)
        .output()
        .expect("cargo check generated SDK");
    assert!(
        output.status.success(),
        "generated SDK must compile on pinned IR\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    // Runtime wire behaviour in the generated crate: attach://
    // references fail closed unless a collected file part carries
    // the attachment name (no silent loss of String-typed refs).
    let tests_dir = sdk.join("tests");
    std::fs::create_dir_all(&tests_dir).unwrap();
    std::fs::write(
        tests_dir.join("attach_refs.rs"),
        r#"
use tba_generated_sdk::*;

#[test]
fn unresolved_attach_ref_fails_closed() {
    let payload = SendPhoto::new(SendPhotoPhoto::V1("attach://nope.png".to_string()));
    let err = payload.multipart_body("boundary42").unwrap_err();
    assert_eq!(err.to_string(), "unresolved attach:// reference");
}

#[test]
fn resolved_attach_ref_renders_file_part() {
    let payload = SendPhoto::new(SendPhotoPhoto::InputFile(InputFile::bytes(
        "pic.png",
        b"abc".to_vec(),
    )));
    let body = payload.multipart_body("boundary42").expect("matched attach ref renders");
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("filename=\"pic.png\""), "{text}");
    assert!(text.contains("abc"), "file bytes must be in body: {text}");
    assert!(!text.contains("attach://pic.png"), "ref must not ride as text: {text}");
}

#[test]
fn unnamed_bytes_file_fails_with_clear_error() {
    let payload = SendPhoto::new(SendPhotoPhoto::InputFile(InputFile::bytes(
        "",
        b"x".to_vec(),
    )));
    let err = payload.multipart_body("boundary42").unwrap_err();
    assert_eq!(err.to_string(), "file has no usable attachment name");
}

#[test]
fn nested_unresolved_attach_ref_fails_closed() {
    // String-typed media inside a JSON text part: the collector
    // cannot originate this reference, so it must fail closed
    // instead of dangling inside the media JSON.
    let photo = InputMediaPhoto {
        r#type: InputMediaPhotoType::Photo,
        media: "attach://nope.png".to_string(),
        caption: None,
        parse_mode: None,
        caption_entities: None,
        show_caption_above_media: None,
        has_spoiler: None,
    };
    let payload = SendMediaGroup::new(
        SendMediaGroupChatId::V0(7),
        vec![SendMediaGroupMedia::InputMediaPhoto(photo)],
    );
    let err = payload.multipart_body("boundary42").unwrap_err();
    assert_eq!(err.to_string(), "unresolved attach:// reference");
}
"#,
    )
    .unwrap();
    // Differential wire shapes for the 41 lexical wire-parity
    // incidents: standalone emits one payload with optional
    // either-or fields where teloxide splits payloads. Pin that
    // the *wire* JSON for each teloxide variant shape is exactly
    // reproducible from the standalone payload (API-shape diff,
    // wire-equivalent), for every incident family.
    std::fs::write(
        tests_dir.join("wire_parity.rs"),
        r#"
use tba_generated_sdk::*;

#[test]
fn edit_message_text_wire_matches_teloxide_split_shapes() {
    let mut chat = EditMessageText::new();
    chat.chat_id = Some(EditMessageTextChatId::V0(7));
    chat.message_id = Some(9);
    chat.text = Some("hi".to_string());
    assert_eq!(
        serde_json::to_value(&chat).unwrap(),
        serde_json::json!({"chat_id": 7, "message_id": 9, "text": "hi"})
    );
    let mut inline = EditMessageText::new();
    inline.inline_message_id = Some("inline".to_string());
    inline.text = Some("hi".to_string());
    assert_eq!(
        serde_json::to_value(&inline).unwrap(),
        serde_json::json!({"inline_message_id": "inline", "text": "hi"})
    );
}

#[test]
fn edit_message_text_return_decodes_both_teloxide_variants() {
    let msg: EditMessageTextReturnType = serde_json::from_value(serde_json::json!({
        "message_id": 9, "date": 1700000000, "chat": {"id": 7, "type": "private"}
    }))
    .expect("chat variant decodes as Message");
    assert!(matches!(msg, EditMessageTextReturnType::Message(_)), "{msg:?}");
    let tru: EditMessageTextReturnType = serde_json::from_value(serde_json::json!(true))
        .expect("inline variant decodes as True");
    assert!(matches!(tru, EditMessageTextReturnType::V1(True)), "{tru:?}");
    assert!(serde_json::from_value::<EditMessageTextReturnType>(serde_json::json!(false)).is_err());
}

#[test]
fn edit_message_caption_wire_matches_teloxide_split_shapes() {
    let mut chat = EditMessageCaption::new();
    chat.chat_id = Some(EditMessageCaptionChatId::V0(7));
    chat.message_id = Some(9);
    chat.caption = Some("cap".to_string());
    assert_eq!(
        serde_json::to_value(&chat).unwrap(),
        serde_json::json!({"chat_id": 7, "message_id": 9, "caption": "cap"})
    );
    let mut inline = EditMessageCaption::new();
    inline.inline_message_id = Some("inline".to_string());
    inline.caption = Some("cap".to_string());
    assert_eq!(
        serde_json::to_value(&inline).unwrap(),
        serde_json::json!({"inline_message_id": "inline", "caption": "cap"})
    );
}

#[test]
fn get_game_high_scores_wire_matches_target_message_shapes() {
    let mut common = GetGameHighScores::new(42);
    common.chat_id = Some(7);
    common.message_id = Some(9);
    assert_eq!(
        serde_json::to_value(&common).unwrap(),
        serde_json::json!({"user_id": 42, "chat_id": 7, "message_id": 9})
    );
    let mut inline = GetGameHighScores::new(42);
    inline.inline_message_id = Some("inline".to_string());
    assert_eq!(
        serde_json::to_value(&inline).unwrap(),
        serde_json::json!({"user_id": 42, "inline_message_id": "inline"})
    );
}

#[test]
fn send_gift_wire_matches_teloxide_split_shapes() {
    let mut by_user = SendGift::new("gift1".to_string());
    by_user.user_id = Some(42);
    assert_eq!(
        serde_json::to_value(&by_user).unwrap(),
        serde_json::json!({"user_id": 42, "gift_id": "gift1"})
    );
    let mut by_chat = SendGift::new("gift1".to_string());
    by_chat.chat_id = Some(SendGiftChatId::V0(7));
    assert_eq!(
        serde_json::to_value(&by_chat).unwrap(),
        serde_json::json!({"chat_id": 7, "gift_id": "gift1"})
    );
}

#[test]
fn set_game_score_wire_matches_teloxide_split_shapes() {
    let mut chat = SetGameScore::new(42, 100);
    chat.chat_id = Some(7);
    chat.message_id = Some(9);
    assert_eq!(
        serde_json::to_value(&chat).unwrap(),
        serde_json::json!({"user_id": 42, "score": 100, "chat_id": 7, "message_id": 9})
    );
    let mut inline = SetGameScore::new(42, 100);
    inline.inline_message_id = Some("inline".to_string());
    assert_eq!(
        serde_json::to_value(&inline).unwrap(),
        serde_json::json!({"user_id": 42, "score": 100, "inline_message_id": "inline"})
    );
}
"#,
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["test", "--offline", "--manifest-path"])
        .arg(sdk.join("Cargo.toml"))
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("TMPDIR", &target_dir)
        .output()
        .expect("cargo test generated SDK attach refs");
    assert!(
        output.status.success(),
        "generated SDK attach:// runtime test must pass\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
