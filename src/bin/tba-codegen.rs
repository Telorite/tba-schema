// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! IR-driven code generator CLI: documented Bot API IR -> resolved
//! contract -> backend emission (first backend: Teloxide-flavoured
//! serde types/payloads). Exit 2 = contract validation failed;
//! unsupported boundaries are reported, never silently skipped.

use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;
use tba_schema::contract::{DocumentedIr, parse_teloxide_ir, resolve, resolve_strict};

#[derive(Parser)]
#[command(
    version,
    about = "Generate experimental SDK types from documented Bot API IR"
)]
struct Args {
    /// Input documented-ir.json (standalone mode; not needed with --teloxide-out)
    #[arg(long)]
    input: Option<PathBuf>,
    /// Output directory (created if missing)
    #[arg(long)]
    out: Option<PathBuf>,
    /// Teloxide backend mode: generate the teloxide backend
    /// fragment (generated files only; overlay onto a full teloxide
    /// checkout) into this staging directory (must not exist).
    #[arg(long)]
    teloxide_out: Option<PathBuf>,
    /// Teloxide IR json (default: <profiles-dir>/teloxide/bot_api_ir.json)
    #[arg(long)]
    teloxide_ir: Option<PathBuf>,
    /// schema_overrides.json (default: <profiles-dir>/teloxide/schema_overrides.json)
    #[arg(long)]
    teloxide_overrides: Option<PathBuf>,
    /// Directory holding teloxide-*-profile.json fixtures
    #[arg(long)]
    teloxide_profiles_dir: Option<PathBuf>,
    /// Existing teloxide checkout (for payloads.rs/requester.rs/
    /// local_macros.rs inputs and rustfmt.toml)
    #[arg(long)]
    teloxide_existing_tree: Option<PathBuf>,
    /// Rustfmt binary for teloxide mode
    #[arg(long)]
    rustfmt: Option<String>,
    /// Check mode: compare --teloxide-out against freshly generated
    /// artifacts (missing/extra/differing reported, nothing written)
    #[arg(long)]
    check: bool,
    /// Compare the full candidate output byte-for-byte against a clean,
    /// explicitly pinned Teloxide checkout. Does not stage or write output.
    #[arg(
        long,
        requires_all = ["teloxide_existing_tree", "teloxide_expected_commit"],
        conflicts_with_all = ["teloxide_out", "check", "teloxide_ir", "teloxide_overrides", "input", "out"]
    )]
    verify_teloxide: bool,
    /// Full commit SHA of the Teloxide checkout to verify.
    #[arg(long, requires = "teloxide_existing_tree")]
    teloxide_expected_commit: Option<String>,
    /// Generate type modules for the current Teloxide layout, with normal rustfmt.
    #[arg(long, requires = "teloxide_expected_commit", conflicts_with_all = ["teloxide_ir", "teloxide_overrides"])]
    teloxide_current_types: bool,
    /// Strict release gate (three levels): contract diagnostics
    /// and non-allowlisted input (extractor) diagnostics fail via
    /// resolve_strict, and emit-level losses (new report
    /// diagnostics or unsupported objects) fail before anything is
    /// written — all with exit 2 instead of being reported while
    /// generation proceeds (research lowering).
    #[arg(long)]
    strict: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    if args.teloxide_out.is_some() || args.verify_teloxide {
        return run_teloxide(&args);
    }
    let (Some(input), Some(out)) = (args.input.as_ref(), args.out.as_ref()) else {
        eprintln!("error: --input and --out are required (or use --teloxide-out)");
        return ExitCode::from(2);
    };
    let text = match std::fs::read_to_string(input) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", input.display());
            return ExitCode::from(2);
        }
    };
    // Format auto-detection: teloxide `tba-dom-ir/1` envelopes go
    // through the adapter into the same DocumentedIr/Contract.
    let is_teloxide_ir = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| v.get("format").and_then(|f| f.as_str()).map(str::to_string))
        .as_deref()
        == Some("tba-dom-ir/1");
    let doc: DocumentedIr = if is_teloxide_ir {
        match parse_teloxide_ir(&text) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("error: invalid teloxide IR: {e}");
                return ExitCode::from(2);
            }
        }
    } else {
        match serde_json::from_str(&text) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("error: invalid documented IR: {e}");
                return ExitCode::from(2);
            }
        }
    };
    let contract = match if args.strict {
        resolve_strict(&doc)
    } else {
        resolve(&doc)
    } {
        Ok(c) => c,
        Err(errors) => {
            for e in &errors {
                eprintln!("error: {e}");
            }
            return ExitCode::from(2);
        }
    };
    let output = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        tba_schema::codegen::emit(&contract)
    })) {
        Ok(o) => o,
        Err(p) => {
            eprintln!("error: panic during emit: {}", panic_message(p));
            return ExitCode::from(2);
        }
    };
    if args.strict {
        // Level 3 (emit): losses visible only at generation time
        // must not exit SUCCESS. Contract diagnostics were already
        // gated by resolve_strict; anything new in the report is
        // an emit-level loss. Nothing is written on failure.
        let mut failed = false;
        for d in &output.report.diagnostics {
            if !contract.diagnostics.contains(d) {
                eprintln!("error: strict emit diagnostic: {d}");
                failed = true;
            }
        }
        if !output.report.unsupported_objects.is_empty() {
            eprintln!(
                "error: strict: {} unsupported objects at emit level: {:?}",
                output.report.unsupported_objects.len(),
                output.report.unsupported_objects
            );
            failed = true;
        }
        if failed {
            return ExitCode::from(2);
        }
    }
    if let Err(e) = std::fs::create_dir_all(out) {
        eprintln!("error: cannot create {}: {e}", out.display());
        return ExitCode::from(2);
    }
    for (name, content) in &output.files {
        if let Err(e) = std::fs::write(out.join(name), content) {
            eprintln!("error: cannot write {name}: {e}");
            return ExitCode::from(2);
        }
    }
    let report = match serde_json::to_string_pretty(&output.report) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: cannot serialize report: {e}");
            return ExitCode::from(2);
        }
    };
    if let Err(e) = std::fs::write(out.join("report.json"), format!("{report}\n")) {
        eprintln!("error: cannot write report.json: {e}");
        return ExitCode::from(2);
    }
    for d in &output.report.diagnostics {
        eprintln!("diagnostic: {d}");
    }
    println!(
        "api_version={} objects={} methods={} unsupported_objects={} diagnostics={}",
        output.report.api_version,
        output.report.objects,
        output.report.methods,
        output.report.unsupported_objects.len(),
        output.report.diagnostics.len()
    );
    ExitCode::SUCCESS
}

fn panic_message(p: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else {
        "unknown panic".to_string()
    }
}

fn read_or_err(path: &std::path::Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn run_teloxide(args: &Args) -> ExitCode {
    use tba_schema::teloxide_backend::tree::{
        TeloxideTreeInputs, check_tree, compare_teloxide_sources,
        generate_teloxide_tree_with_type_layout, manifest_text,
    };
    let profiles_dir = args
        .teloxide_profiles_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from("tests/fixtures"));
    let ir_path = args
        .teloxide_ir
        .clone()
        .unwrap_or_else(|| profiles_dir.join("teloxide/bot_api_ir.json"));
    let ov_path = args
        .teloxide_overrides
        .clone()
        .unwrap_or_else(|| profiles_dir.join("teloxide/schema_overrides.json"));
    let existing_tree = match &args.teloxide_existing_tree {
        Some(p) => p.clone(),
        None => {
            eprintln!("error: --teloxide-existing-tree is required in teloxide mode");
            return ExitCode::from(2);
        }
    };
    let src_dir = existing_tree.join("crates/teloxide-core/src");
    let (ir_path, ov_path) = if args.verify_teloxide || args.teloxide_current_types {
        (
            src_dir.join("codegen/bot_api_ir.json"),
            src_dir.join("codegen/schema_overrides.json"),
        )
    } else {
        (ir_path, ov_path)
    };
    let rustfmt = args
        .rustfmt
        .clone()
        .unwrap_or_else(|| std::env::var("TBA_RUSTFMT").unwrap_or_else(|_| "rustfmt".to_string()));
    let toml = existing_tree.join("rustfmt.toml");
    if !toml.is_file() {
        eprintln!(
            "error: rustfmt.toml not found at {} (existing tree must be a teloxide checkout)",
            toml.display()
        );
        return ExitCode::from(2);
    }
    // rustfmt.toml content is pinned by hash (PROVENANCE.json):
    // a wrong/empty file here would silently change formatting.
    {
        use sha2::Digest;
        use std::fmt::Write as _;
        match std::fs::read(&toml) {
            Ok(bytes) => {
                let mut h = sha2::Sha256::new();
                h.update(&bytes);
                let mut hex = String::with_capacity(64);
                for b in h.finalize() {
                    let _ = write!(hex, "{b:02x}");
                }
                if hex != "ee2d1562dedc55a1840c1fa7c0aecc2eecc9fb94d7808a2e70f4584403aa5300" {
                    eprintln!(
                        "error: rustfmt.toml sha256 {hex} != pinned ee2d1562... (wrong teloxide checkout?)"
                    );
                    return ExitCode::from(2);
                }
            }
            Err(e) => {
                eprintln!("error: cannot read {}: {e}", toml.display());
                return ExitCode::from(2);
            }
        }
    }
    // The existing tree supplies splice inputs (payloads.rs,
    // requester.rs, local_macros.rs outside-block content): refuse
    // a checkout at an unpinned commit when git metadata is present.
    if existing_tree.join(".git").exists() {
        let head = std::process::Command::new("git")
            .args(["-C"])
            .arg(&existing_tree)
            .args(["rev-parse", "HEAD"])
            .output();
        let allowed = [
            "be8d14bd5940b0be26fac7a94b94c63302e82d8a",
            "f64183183897a34fc5a7af8c29db7eac52f27b53",
        ];
        match head {
            Ok(o) if o.status.success() => {
                let sha = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if let Some(expected) = &args.teloxide_expected_commit {
                    if expected.len() != 40
                        || !expected
                            .bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                        || &sha != expected
                    {
                        eprintln!(
                            "error: pinned Teloxide HEAD mismatch: expected {expected}, found {sha}"
                        );
                        return ExitCode::from(2);
                    }
                } else if !allowed.contains(&sha.as_str()) {
                    eprintln!(
                        "error: --teloxide-existing-tree HEAD {sha} is not a pinned teloxide commit (be8d14bd/f6418318)"
                    );
                    return ExitCode::from(2);
                }
            }
            _ => {
                eprintln!("error: cannot determine HEAD of --teloxide-existing-tree via git");
                return ExitCode::from(2);
            }
        }
        // HEAD pin alone does not pin content: a dirty checkout at
        // the pinned SHA could carry edited splice inputs. Refuse
        // tracked modifications (untracked files are ignored).
        let dirty = std::process::Command::new("git")
            .args(["-C"])
            .arg(&existing_tree)
            .args(["status", "--porcelain", "--untracked-files=no"])
            .output();
        match dirty {
            Ok(o) if o.status.success() => {
                if !o.stdout.is_empty() {
                    eprintln!(
                        "error: --teloxide-existing-tree has tracked modifications (dirty checkout at pinned HEAD is not pinned content): {}",
                        String::from_utf8_lossy(&o.stdout)
                            .lines()
                            .next()
                            .unwrap_or("")
                    );
                    return ExitCode::from(2);
                }
            }
            _ => {
                eprintln!(
                    "error: cannot determine cleanliness of --teloxide-existing-tree via git"
                );
                return ExitCode::from(2);
            }
        }
    } else {
        if args.teloxide_expected_commit.is_some() {
            eprintln!("error: an explicit Teloxide pin requires a Git checkout");
            return ExitCode::from(2);
        }
        eprintln!(
            "diagnostic: --teloxide-existing-tree has no .git metadata; commit pin not enforced"
        );
    }
    let load = |name: &str| -> Result<String, String> { read_or_err(&profiles_dir.join(name)) };
    let gen_tree = || {
        let ir_text = read_or_err(&ir_path)?;
        let doc = parse_teloxide_ir(&ir_text)?;
        // Teloxide lane: resolve() + get_schema strictness (fallbacks
        // are errors in tree generation). resolve_strict also rejects
        // teloxide-handwritten placeholder objects (InputFile etc.)
        // that are outside the generated surface by design: gate
        // unsupported objects against that explicit allowlist instead
        // of swallowing all diagnostics (others are printed).
        let contract = resolve(&doc).map_err(|e| e.join("; "))?;
        const SUPPORTED_UNSUPPORTED: [&str; 10] = [
            "CommunityChatRemoved",
            "ForumTopicClosed",
            "ForumTopicReopened",
            "GeneralForumTopicHidden",
            "GeneralForumTopicUnhidden",
            "VideoChatStarted",
            "PaidMessagesWaived",
            "DisabledButton",
            "InputFile",
            "CallbackGame",
        ];
        for (name, kind) in &contract.unsupported_objects {
            if !SUPPORTED_UNSUPPORTED.contains(&name.as_str()) {
                return Err(format!(
                    "unsupported object {name} (kind={kind}) is not in the teloxide-lane allowlist"
                ));
            }
        }
        for d in &contract.diagnostics {
            eprintln!("diagnostic: {d}");
        }
        let mut profile = tba_schema::teloxide_backend::parse_profile(&read_or_err(&ov_path)?)?;
        profile.strict_pins = true;
        if args.teloxide_current_types {
            tba_schema::teloxide_backend::check_no_redundant_rust_argument_bindings(
                &contract, &profile,
            )?;
        }
        if args.teloxide_current_types
            && profile
                .methods
                .get("sendMediaGroup")
                .is_some_and(|method| method.param_ty.contains_key("media"))
        {
            return Err("sendMediaGroup.media is derived from the official IR; remove its param_ty override".into());
        }
        let object_profile = tba_schema::teloxide_backend::objects::parse_object_profile(&load(
            "teloxide-object-profile.json",
        )?)?;
        let input_media_profile_v =
            tba_schema::teloxide_backend::input_media::parse_input_media_profile(&load(
                "teloxide-input-media-profile.json",
            )?)?;
        let passport_profile_v = tba_schema::teloxide_backend::passport::parse_passport_profile(
            &load("teloxide-passport-profile.json")?,
        )?;
        let poll_type_profile_v = tba_schema::teloxide_backend::poll_type::parse_poll_type_profile(
            &load("teloxide-poll-type-profile.json")?,
        )?;
        let file_profile_v = tba_schema::teloxide_backend::file::parse_file_profile(&load(
            "teloxide-file-profile.json",
        )?)?;
        let poll_profile_v = tba_schema::teloxide_backend::poll::parse_poll_profile(&load(
            "teloxide-poll-profile.json",
        )?)?;
        let unique_gift_profile_v =
            tba_schema::teloxide_backend::unique_gift::parse_unique_gift_profile(&load(
                "teloxide-unique-gift-profile.json",
            )?)?;
        let input_poll_option_profile_v =
            tba_schema::teloxide_backend::input_poll_option::parse_input_poll_option_profile(
                &load("teloxide-input-poll-option-profile.json")?,
            )?;
        let mut inaccessible_profile_v =
            tba_schema::teloxide_backend::inaccessible::parse_inaccessible_profile(&load(
                "teloxide-inaccessible-profile.json",
            )?)?;
        if args.teloxide_current_types {
            // The archive fixture is pinned to the historical consumer. The
            // explicit current-layout flag selects the reviewed current policy.
            inaccessible_profile_v.current_direct_date_decode.get_or_insert(
                tba_schema::teloxide_backend::inaccessible::DirectDateDecode::AllowMissingValidateZero,
            );
        }
        let poll_answer_profile_v =
            tba_schema::teloxide_backend::poll_answer::parse_poll_answer_profile(&load(
                "teloxide-poll-answer-profile.json",
            )?)?;
        let reaction_profile_v = tba_schema::teloxide_backend::reaction::parse_reaction_profile(
            &load("teloxide-reaction-profile.json")?,
        )?;
        let iq_button_profile_v = tba_schema::teloxide_backend::iq_button::parse_iq_button_profile(
            &load("teloxide-iq-button-profile.json")?,
        )?;
        let ik_button_profile_v = tba_schema::teloxide_backend::ik_button::parse_ik_button_profile(
            &load("teloxide-ik-button-profile.json")?,
        )?;
        let keyboard_button_profile_v =
            tba_schema::teloxide_backend::keyboard_button::parse_keyboard_button_profile(&load(
                "teloxide-keyboard-button-profile.json",
            )?)?;
        let bot_full_info_profile_v =
            tba_schema::teloxide_backend::bot_full_info::parse_bot_full_info_profile(&load(
                "teloxide-bot-full-info-profile.json",
            )?)?;
        let sticker_set_profile_v =
            tba_schema::teloxide_backend::sticker_set::parse_sticker_set_profile(&load(
                "teloxide-sticker-set-profile.json",
            )?)?;
        let sticker_profile_v = tba_schema::teloxide_backend::sticker::parse_sticker_profile(
            &load("teloxide-sticker-profile.json")?,
        )?;
        let external_reply_profile_v =
            tba_schema::teloxide_backend::external_reply::parse_external_reply_profile(&load(
                "teloxide-external-reply-profile.json",
            )?)?;
        let transaction_profile_v =
            tba_schema::teloxide_backend::transaction::parse_transaction_profile(&load(
                "teloxide-transaction-profile.json",
            )?)?;
        let encrypted_passport_profile_v =
            tba_schema::teloxide_backend::encrypted_passport::parse_encrypted_passport_profile(
                &load("teloxide-encrypted-passport-profile.json")?,
            )?;
        let chat_permissions_profile_v =
            tba_schema::teloxide_backend::chat_permissions::parse_chat_permissions_profile(&load(
                "teloxide-chat-permissions-profile.json",
            )?)?;
        let response_params_profile_v =
            tba_schema::teloxide_backend::response_params::parse_response_params_profile(&load(
                "teloxide-response-params-profile.json",
            )?)?;
        let poll_type_enum_profile_v =
            tba_schema::teloxide_backend::poll_type_enum::parse_poll_type_enum_profile(&load(
                "teloxide-poll-type-enum-profile.json",
            )?)?;
        let message_id_profile_v =
            tba_schema::teloxide_backend::message_id::parse_message_id_profile(&load(
                "teloxide-message-id-profile.json",
            )?)?;
        let rich_profile_v = tba_schema::teloxide_backend::rich::parse_rich_profile(&load(
            "teloxide-rich-profile.json",
        )?)?;
        let input_rich_profile_v =
            tba_schema::teloxide_backend::input_rich::parse_input_rich_profile(&load(
                "teloxide-input-rich-profile.json",
            )?)?;
        let chat_profile_v = tba_schema::teloxide_backend::chat::parse_chat_profile(&load(
            "teloxide-chat-profile.json",
        )?)?;
        let chat_full_profile_v = tba_schema::teloxide_backend::chat_full::parse_chat_full_profile(
            &load("teloxide-chat-full-profile.json")?,
        )?;
        let chat_member_profile_v =
            tba_schema::teloxide_backend::chat_member::parse_chat_member_profile(&load(
                "teloxide-chat-member-profile.json",
            )?)?;
        let message_entity_profile_v =
            tba_schema::teloxide_backend::message_entity::parse_message_entity_profile(&load(
                "teloxide-message-entity-profile.json",
            )?)?;
        let message_profile_v = tba_schema::teloxide_backend::message::parse_message_profile(
            &load("teloxide-message-profile.json")?,
        )?;
        let update_profile_v = tba_schema::teloxide_backend::update::parse_update_profile(&load(
            "teloxide-update-profile.json",
        )?)?;
        let existing_payload_mods =
            read_or_err(&existing_tree.join("crates/teloxide-core/src/payloads.rs"))?;
        let existing_requester =
            read_or_err(&existing_tree.join("crates/teloxide-core/src/requests/requester.rs"))?;
        let existing_macros =
            read_or_err(&existing_tree.join("crates/teloxide-core/src/local_macros.rs"))?;
        // Existing type files for #[cfg(test)] preservation.
        let mut existing_type_files: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        {
            let types_dir = existing_tree.join("crates/teloxide-core/src/types");
            let entries = std::fs::read_dir(&types_dir)
                .map_err(|e| format!("cannot read {}: {e}", types_dir.display()))?;
            for entry in entries {
                let entry = entry.map_err(|e| e.to_string())?;
                let path = entry.path();
                if path.extension().is_some_and(|x| x == "rs") {
                    let fname = entry.file_name().to_string_lossy().to_string();
                    let contents = read_or_err(&path)?;
                    existing_type_files.insert(format!("types/{fname}"), contents);
                }
            }
        }
        let inputs = TeloxideTreeInputs {
            contract: &contract,
            profile: &profile,
            object_profile: &object_profile,
            input_media_profile: &input_media_profile_v,
            passport_profile: &passport_profile_v,
            poll_type_profile: &poll_type_profile_v,
            file_profile: &file_profile_v,
            poll_profile: &poll_profile_v,
            unique_gift_profile: &unique_gift_profile_v,
            input_poll_option_profile: &input_poll_option_profile_v,
            inaccessible_profile: &inaccessible_profile_v,
            poll_answer_profile: &poll_answer_profile_v,
            reaction_profile: &reaction_profile_v,
            iq_button_profile: &iq_button_profile_v,
            ik_button_profile: &ik_button_profile_v,
            keyboard_button_profile: &keyboard_button_profile_v,
            bot_full_info_profile: &bot_full_info_profile_v,
            sticker_set_profile: &sticker_set_profile_v,
            sticker_profile: &sticker_profile_v,
            external_reply_profile: &external_reply_profile_v,
            transaction_profile: &transaction_profile_v,
            encrypted_passport_profile: &encrypted_passport_profile_v,
            chat_permissions_profile: &chat_permissions_profile_v,
            response_params_profile: &response_params_profile_v,
            poll_type_enum_profile: &poll_type_enum_profile_v,
            message_id_profile: &message_id_profile_v,
            rich_profile: &rich_profile_v,
            input_rich_profile: &input_rich_profile_v,
            chat_profile: &chat_profile_v,
            chat_full_profile: &chat_full_profile_v,
            chat_member_profile: &chat_member_profile_v,
            message_entity_profile: &message_entity_profile_v,
            message_profile: &message_profile_v,
            update_profile: &update_profile_v,
            existing_payload_mods: &existing_payload_mods,
            existing_requester: &existing_requester,
            existing_macros: &existing_macros,
            existing_type_files: &existing_type_files,
            rustfmt: &rustfmt,
            rustfmt_toml: &toml,
        };
        generate_teloxide_tree_with_type_layout(&inputs, args.teloxide_current_types)
    };
    // Generation must fail with exit 2, never panic-exit (101):
    // splice-marker/rustfmt/patch panics in the backend are
    // converted here at the CLI boundary.
    let result: Result<std::collections::BTreeMap<String, String>, String> =
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(gen_tree)) {
            Ok(r) => r,
            Err(p) => Err(format!(
                "panic during teloxide generation: {}",
                panic_message(p)
            )),
        };
    let files = match result {
        Ok(f) => f,
        Err(e) => {
            eprintln!("error: teloxide generation failed: {e}");
            return ExitCode::from(2);
        }
    };
    if args.verify_teloxide {
        return match compare_teloxide_sources(&src_dir, &files) {
            Ok((missing, extra, differing)) => {
                for path in &missing {
                    eprintln!("missing: {path}");
                }
                for path in &extra {
                    eprintln!("extra generated payload: {path}");
                }
                for path in &differing {
                    eprintln!("differing: {path}");
                }
                if missing.is_empty() && extra.is_empty() && differing.is_empty() {
                    println!("teloxide checkout parity OK ({} files)", files.len());
                    ExitCode::SUCCESS
                } else {
                    eprintln!(
                        "teloxide checkout parity failed: {} missing, {} extra, {} differing",
                        missing.len(),
                        extra.len(),
                        differing.len()
                    );
                    ExitCode::from(1)
                }
            }
            Err(error) => {
                eprintln!("error: cannot compare Teloxide source tree: {error}");
                ExitCode::from(2)
            }
        };
    }
    let out_dir = args.teloxide_out.as_ref().unwrap();
    if args.check {
        return match check_tree(out_dir, &files) {
            Ok((missing, extra, differing)) => {
                let mut differing = differing;
                // Verify the sha256 manifest itself.
                let expect_manifest = manifest_text(&files);
                match std::fs::read_to_string(out_dir.join("manifest.sha256")) {
                    Ok(m) if m == expect_manifest => {}
                    _ => differing.push("manifest.sha256".to_string()),
                }
                for p in &missing {
                    eprintln!("missing: {p}");
                }
                for p in &extra {
                    eprintln!("extra: {p}");
                }
                for p in &differing {
                    eprintln!("differing: {p}");
                }
                if missing.is_empty() && extra.is_empty() && differing.is_empty() {
                    println!("teloxide tree check OK ({} files)", files.len());
                    ExitCode::SUCCESS
                } else {
                    ExitCode::from(1)
                }
            }
            Err(e) => {
                eprintln!("error: check failed: {e}");
                ExitCode::from(2)
            }
        };
    }
    if out_dir.exists() {
        eprintln!(
            "error: output directory {} already exists (use --check or remove it)",
            out_dir.display()
        );
        return ExitCode::from(2);
    }
    // Unique staging dir with ownership marker: never delete a
    // pre-existing directory that we did not create in this run.
    let staging = out_dir.with_extension(format!("staging-{}", std::process::id()));
    if staging.exists() {
        eprintln!(
            "error: staging directory {} already exists; refusing to reuse",
            staging.display()
        );
        return ExitCode::from(2);
    }
    let marker = staging.join(".tba-codegen-staging");
    let write_all = |staging: &std::path::Path, marker: &std::path::Path| -> Result<(), String> {
        std::fs::create_dir_all(staging)
            .map_err(|e| format!("cannot create staging {}: {e}", staging.display()))?;
        std::fs::write(marker, "tba-codegen staging\n")
            .map_err(|e| format!("cannot write staging marker: {e}"))?;
        for (path, contents) in &files {
            // Artifact paths must stay inside staging (no `..`).
            if std::path::Path::new(path)
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(format!("artifact path {path} escapes staging directory"));
            }
            let dest = staging.join(path);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            }
            std::fs::write(&dest, contents)
                .map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
        }
        let manifest = manifest_text(&files);
        std::fs::write(staging.join("manifest.sha256"), &manifest)
            .map_err(|e| format!("cannot write manifest: {e}"))?;
        Ok(())
    };
    if let Err(e) = write_all(&staging, &marker) {
        // Clean up only the staging dir we created and marked
        // (never a pre-existing/symlinked directory).
        if staging.is_dir() && !staging.is_symlink() && marker.exists() {
            let _ = std::fs::remove_dir_all(&staging);
        }
        eprintln!("error: staging write failed: {e}");
        return ExitCode::from(2);
    }
    // The marker is ownership proof for cleanup, not output:
    // remove it before the rename so it never ships.
    let _ = std::fs::remove_file(&marker);
    if out_dir.exists() {
        if staging.is_dir() && !staging.is_symlink() {
            let _ = std::fs::remove_dir_all(&staging);
        }
        eprintln!(
            "error: output directory {} appeared during generation; refusing to replace",
            out_dir.display()
        );
        return ExitCode::from(2);
    }
    if let Err(e) = std::fs::rename(&staging, out_dir) {
        eprintln!("error: cannot rename staging into place: {e}");
        return ExitCode::from(2);
    }
    println!(
        "teloxide tree generated: {} files -> {}",
        files.len(),
        out_dir.display()
    );
    ExitCode::SUCCESS
}
