use std::process::Command;

#[test]
fn unknown_recording_state_cannot_authorize_a_profile_write() {
    let output = Command::new(env!("CARGO_BIN_EXE_scarlettctl"))
        .args(["profile", "live-guitar", "--simulate", "recording-unknown"])
        .output()
        .expect("run scarlettctl");
    let report = String::from_utf8(output.stdout).expect("UTF-8 report");
    assert_eq!(
        report.lines().last(),
        Some("result=unavailable"),
        "unknown recording admission must be reported before a change"
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(!report.contains("attempt "));
}
