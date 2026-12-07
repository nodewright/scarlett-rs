use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_scarlettctl"))
        .args(args)
        .output()
        .expect("execute scarlettctl")
}

fn simulate(case: &str) -> (bool, String) {
    let output = run(&["profile", "live-guitar", "--simulate", case]);
    (
        output.status.success(),
        String::from_utf8(output.stdout).expect("UTF-8 report"),
    )
}

const START: &str =
    "inst=off direct-monitor=off rate=44100 quantum=256 ch2-to-ardour=off mic-in-guitar=on";
const TARGET: &str =
    "inst=on direct-monitor=off rate=48000 quantum=128 ch2-to-ardour=on mic-in-guitar=off";

#[test]
fn routing_failure_restores_inst_without_reporting_success() {
    let (ok, report) = simulate("route-failure");
    assert!(!ok && !report.contains("result=verified"));
    assert!(
        report.contains("attempt inst=on\nattempt graph") && report.contains("attempt inst=off\n"),
        "failed routing must undo the accepted Inst switch"
    );
    assert!(report.contains("result=failed step=graph recovery=restored"));
    assert!(report.contains(&format!("after: {START}\n")));
}

#[test]
fn success_requires_real_readback_and_matching_recordings_need_no_writes() {
    for (case, expected_writes) in [("ready", 3), ("matched", 0), ("recording-matched", 0)] {
        let (ok, report) = simulate(case);
        assert!(ok, "{case}: {report}");
        assert!(report.contains(&format!("result=verified\nafter: {TARGET}")));
        assert_eq!(report.matches("attempt ").count(), expected_writes);
    }
    let default = run(&["profile", "live-guitar", "--simulate"]);
    assert!(default.status.success());
    assert_eq!(default.stdout, simulate("ready").1.as_bytes());
}

#[test]
fn busy_unsupported_and_unknown_preflight_do_not_write() {
    for (case, status) in [
        ("recording", "busy"),
        ("contended", "busy"),
        ("unsupported", "unsupported"),
        ("unreadable", "unavailable"),
    ] {
        let (ok, report) = simulate(case);
        assert!(!ok);
        assert!(report.contains(&format!("result={status}\n")));
        assert!(!report.contains("attempt "));
    }
}

#[test]
fn failed_readback_partial_rollback_and_unplug_are_not_success() {
    let (ok, ignored) = simulate("ignored-write");
    assert!(!ok && ignored.contains("step=inst recovery=restored"));
    assert!(!ignored.contains("attempt graph"));
    let (ok, partial) = simulate("rollback-failure");
    assert!(!ok && partial.contains("step=graph recovery=incomplete"));
    assert!(partial.contains(&format!("before: {START}")));
    assert!(partial.contains(&format!(
        "after: {}",
        START.replacen("inst=off", "inst=on", 1)
    )));
    let (ok, unplug) = simulate("disconnect");
    assert!(!ok && unplug.contains("recovery=incomplete"));
    assert!(unplug.contains("after: inst=unknown direct-monitor=unknown"));
}

#[test]
fn help_is_read_only_and_simulation_must_be_explicit() {
    assert!(run(&["--help"]).status.success());
    for args in [
        vec![],
        vec!["profile", "live-guitar"],
        vec!["profile", "live-guitar", "--simulate", "typo"],
        vec!["profile", "live-guitar", "--simulate", "ready", "extra"],
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}
