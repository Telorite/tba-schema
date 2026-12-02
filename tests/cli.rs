// SPDX-License-Identifier: MIT
use std::process::Command;

#[test]
fn status_does_not_claim_completed_work() {
    let output = Command::new(env!("CARGO_BIN_EXE_tba-schema"))
        .arg("status")
        .output()
        .expect("run status");
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("UTF-8 stdout");
    assert!(stdout.contains("p0=pending"));
    assert!(stdout.contains("accepted_contract=none"));
}

#[test]
fn unimplemented_command_fails_closed() {
    let output = Command::new(env!("CARGO_BIN_EXE_tba-schema"))
        .args(["conformance", "run"])
        .output()
        .expect("run unsupported command");
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}
