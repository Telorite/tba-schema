// SPDX-License-Identifier: MIT

use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;
use tba_schema::teloxide_backend::{self, bot_full_info, message};

const HISTORICAL: &str = "be8d14bd5940b0be26fac7a94b94c63302e82d8a";
const CURRENT: &str = "6ad132f3bdd05d926be0290bab08bd83ae2f900c";
const IR: &str = "crates/teloxide-core/src/codegen/bot_api_ir.json";

fn blob(repo: &str, commit: &str, path: &str) -> String {
    let output = Command::new("git")
        .args(["-C", repo, "show", &format!("{commit}:{path}")])
        .output()
        .unwrap();
    assert!(output.status.success(), "missing source {commit}:{path}");
    String::from_utf8(output.stdout).unwrap()
}

fn generated_oracle(mut source: String, rustfmt: &str, toml: &Path) -> String {
    let tests = teloxide_backend::tree::extract_cfg_test_items(&source).unwrap();
    assert!(!tests.is_empty(), "expected pinned source test modules");
    for test in tests {
        assert_eq!(source.matches(&test).count(), 1);
        source = source.replacen(&test, "", 1);
    }
    teloxide_backend::reformat(format!("{}\n", source.trim_end()), rustfmt, toml)
}

#[test]
fn historical_and_current_message_bot_full_info_match_pinned_sources() {
    let Ok(repo) = std::env::var("TBA_MESSAGE_BOT_TELOXIDE_REPO") else {
        eprintln!("set TBA_MESSAGE_BOT_TELOXIDE_REPO to run both pinned-source parity lanes");
        return;
    };
    let rustfmt = std::env::var("TBA_RUSTFMT").expect("use nightly-2026-04-01 rustfmt");
    let version = Command::new(&rustfmt).arg("--version").output().unwrap();
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains("48cc71ee88 2026-03-31"));
    let toml = Path::new(&repo).join("rustfmt.toml");

    let msg =
        message::parse_message_profile(include_str!("fixtures/teloxide-message-profile.json"))
            .unwrap();
    let bot = bot_full_info::parse_bot_full_info_profile(include_str!(
        "fixtures/teloxide-bot-full-info-profile.json"
    ))
    .unwrap();
    for (commit, current, expected_msg, expected_bot) in [
        (
            HISTORICAL,
            false,
            "048347668d56f21b5c7fe497444b69e34f8ee5c13c190b3b2b2f8a80f1c62d9b",
            "0daad4bd779ba82e5cb1f1a3d841756a5ab9cac61b5540c20f2a0e1c69a74138",
        ),
        (
            CURRENT,
            true,
            "bf84650618b7b6daaa55a68cec58334927082d94127b0bd0d1f4b13ddbdad4cd",
            "e5342cf20da13919ebf92ddd5a9248c41c470acadd66bb8cbcaae3e9ed86a689",
        ),
    ] {
        assert_eq!(
            std::fs::read_to_string(&toml).unwrap(),
            blob(&repo, commit, "rustfmt.toml")
        );
        let doc = tba_schema::contract::parse_teloxide_ir(&blob(&repo, commit, IR)).unwrap();
        let contract = tba_schema::contract::resolve(&doc).unwrap();
        let msg_emitter = if current {
            message::generate_current_message_file
        } else {
            message::generate_message_file
        };
        let bot_emitter = if current {
            bot_full_info::generate_current_bot_full_info_file
        } else {
            bot_full_info::generate_bot_full_info_file
        };
        let generated = [
            (
                "message",
                expected_msg,
                msg_emitter(&contract, &msg, &rustfmt, &toml).unwrap(),
            ),
            (
                "bot_full_info",
                expected_bot,
                bot_emitter(&contract, &bot, &rustfmt, &toml).unwrap(),
            ),
        ];
        for (name, expected_hash, generated) in generated {
            let expected = blob(
                &repo,
                commit,
                &format!("crates/teloxide-core/src/types/{name}.rs"),
            );
            assert_eq!(
                format!("{:x}", Sha256::digest(expected.as_bytes())),
                expected_hash
            );
            let oracle = generated_oracle(expected, &rustfmt, &toml);
            assert!(
                generated == oracle,
                "{commit} {name} differs from pinned source after test-module removal"
            );
            eprintln!("{commit} {name}: {} bytes, exact match", generated.len());
        }
    }
}
