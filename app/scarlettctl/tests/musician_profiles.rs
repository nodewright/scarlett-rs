use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_scarlettctl"))
        .args(args)
        .output()
        .expect("execute scarlettctl")
}

fn simulate(args: &[&str]) -> (bool, String) {
    let output = run(args);
    (
        output.status.success(),
        String::from_utf8(output.stdout).expect("UTF-8 report"),
    )
}

#[test]
fn voice_restore_switches_air_direct_monitor_and_restores_prior_state() {
    let (ok, report) = simulate(&[
        "profile",
        "voice-restore",
        "--air",
        "on",
        "--restore",
        "--simulate",
        "ready",
    ]);
    assert!(
        ok && report.contains("simulation=voice-restore\n")
            && report.contains("attempt air=on\n")
            && report.contains("attempt direct-monitor=on\n")
            && report.contains(
                "attempt graph rate=48000 quantum=64 ch2-to-ardour=off mic-in-guitar=off\n"
            )
            && report.contains(
                "result=verified\nafter: air=on direct-monitor=on rate=48000 quantum=64 ch2-to-ardour=off mic-in-guitar=off\n"
            )
            && report.contains("restore attempt air=off\n")
            && report.contains("restore attempt direct-monitor=off\n")
            && report.contains(
                "restore attempt graph rate=48000 quantum=128 ch2-to-ardour=on mic-in-guitar=off\n"
            )
            && report.contains(
                "restore=verified\nrestored: air=off direct-monitor=off rate=48000 quantum=128 ch2-to-ardour=on mic-in-guitar=off\n"
            ),
        "voice-restore must verify switching Air/Direct Monitor and restoring prior reversible state"
    );
}

#[test]
fn live_guitar_and_di_recording_support_128_and_64_frame_quantums() {
    let (ok, report) = simulate(&[
        "profile",
        "live-guitar",
        "--quantum",
        "64",
        "--simulate",
        "ready",
    ]);
    assert!(ok, "live-guitar 64: {report}");
    assert!(report.contains("simulation=live-guitar\n"));
    assert_eq!(report.matches("attempt ").count(), 3);
    assert!(report.contains(
        "result=verified\nafter: inst=on direct-monitor=off rate=48000 quantum=64 ch2-to-ardour=on mic-in-guitar=off\n"
    ));

    let (ok, report) = simulate(&[
        "profile",
        "live-guitar",
        "--quantum",
        "128",
        "--simulate",
        "matched",
    ]);
    assert!(ok, "live-guitar 128 matched: {report}");
    assert_eq!(report.matches("attempt ").count(), 0);
    assert!(report.contains(
        "result=verified\nafter: inst=on direct-monitor=off rate=48000 quantum=128 ch2-to-ardour=on mic-in-guitar=off\n"
    ));

    let (ok, report) = simulate(&["profile", "di-recording", "--simulate"]);
    assert!(ok, "di-recording default: {report}");
    assert!(report.contains("simulation=di-recording\n"));
    assert_eq!(report.matches("attempt ").count(), 3);
    assert!(report.contains(
        "result=verified\nafter: inst=on direct-monitor=off rate=48000 quantum=128 ch2-to-ardour=on mic-in-guitar=off\n"
    ));

    let (ok, report) = simulate(&[
        "profile",
        "di-recording",
        "--quantum",
        "64",
        "--simulate",
        "ready",
    ]);
    assert!(ok, "di-recording 64: {report}");
    assert!(report.contains("simulation=di-recording\n"));
    assert_eq!(report.matches("attempt ").count(), 3);
    assert!(report.contains(
        "result=verified\nafter: inst=on direct-monitor=off rate=48000 quantum=64 ch2-to-ardour=on mic-in-guitar=off\n"
    ));

    for case in ["matched", "recording-matched"] {
        let (ok, report) = simulate(&[
            "profile",
            "di-recording",
            "--quantum",
            "64",
            "--simulate",
            case,
        ]);
        assert!(ok, "di-recording 64 {case}: {report}");
        assert_eq!(report.matches("attempt ").count(), 0);
        assert!(report.contains("result=verified\n"));
    }

    let (ok, report) = simulate(&["profile", "di-recording", "--simulate", "recording"]);
    assert!(!ok);
    assert_eq!(report.matches("attempt ").count(), 0);
    assert!(report.contains("result=busy\n"));
}

#[test]
fn voice_restore_enforces_air_capability_admission_and_rollback() {
    let (ok, report) = simulate(&["profile", "voice-restore", "--simulate"]);
    assert!(ok, "voice-restore default: {report}");
    assert!(report.contains("simulation=voice-restore\n"));
    assert_eq!(report.matches("attempt ").count(), 2);
    assert!(report.contains("attempt direct-monitor=on\n"));
    assert!(
        report
            .contains("attempt graph rate=48000 quantum=64 ch2-to-ardour=off mic-in-guitar=off\n")
    );
    assert!(report.contains(
        "result=verified\nafter: air=off direct-monitor=on rate=48000 quantum=64 ch2-to-ardour=off mic-in-guitar=off\n"
    ));

    for case in ["matched", "recording-matched"] {
        let (ok, report) = simulate(&[
            "profile",
            "voice-restore",
            "--air",
            "off",
            "--simulate",
            case,
        ]);
        assert!(ok, "voice-restore {case}: {report}");
        assert_eq!(report.matches("attempt ").count(), 0);
        assert!(report.contains("result=verified\n"));
    }

    for (case, status) in [
        ("unsupported", "unsupported"),
        ("unreadable", "unavailable"),
        ("recording", "busy"),
        ("contended", "busy"),
        ("recording-unknown", "unavailable"),
    ] {
        let (ok, report) = simulate(&[
            "profile",
            "voice-restore",
            "--air",
            "on",
            "--simulate",
            case,
        ]);
        assert!(!ok, "voice-restore {case}: {report}");
        assert!(report.contains(&format!("result={status}\n")));
        assert_eq!(report.matches("attempt ").count(), 0);
    }

    let (ok, ignored) = simulate(&[
        "profile",
        "voice-restore",
        "--air",
        "on",
        "--simulate",
        "ignored-write",
    ]);
    assert!(!ok, "ignored-write: {ignored}");
    assert!(ignored.contains("result=failed step=air recovery=restored\n"));

    let (ok, route_fail) = simulate(&[
        "profile",
        "voice-restore",
        "--air",
        "on",
        "--simulate",
        "route-failure",
    ]);
    assert!(!ok, "route-failure: {route_fail}");
    assert!(route_fail.contains("result=failed step=graph recovery=restored\n"));
    assert!(route_fail.contains(
        "after: air=off direct-monitor=on rate=48000 quantum=128 ch2-to-ardour=on mic-in-guitar=off\n"
    ));

    let (ok, rollback_fail) = simulate(&[
        "profile",
        "voice-restore",
        "--air",
        "on",
        "--simulate",
        "rollback-failure",
    ]);
    assert!(!ok, "rollback-failure: {rollback_fail}");
    assert!(rollback_fail.contains("result=failed step=graph recovery=incomplete\n"));
    assert!(rollback_fail.contains(
        "after: air=on direct-monitor=on rate=48000 quantum=128 ch2-to-ardour=on mic-in-guitar=off\n"
    ));

    let (ok, unplug) = simulate(&[
        "profile",
        "voice-restore",
        "--air",
        "on",
        "--simulate",
        "disconnect",
    ]);
    assert!(!ok, "disconnect: {unplug}");
    assert!(unplug.contains("result=failed step=graph recovery=incomplete\n"));
    assert!(unplug.contains("after: air=unknown direct-monitor=unknown "));
}

#[test]
fn voice_restore_handles_restore_busy_and_restore_failure() {
    for (case, status) in [("restore-busy", "busy"), ("restore-unknown", "unavailable")] {
        let (ok, report) = simulate(&[
            "profile",
            "voice-restore",
            "--air",
            "on",
            "--restore",
            "--simulate",
            case,
        ]);
        assert!(!ok, "{case}: {report}");
        assert!(report.contains("result=verified\n"));
        assert!(report.contains(&format!("restore={status}\n")));
        assert!(!report.contains("restore attempt "));
    }

    let (ok, failed) = simulate(&[
        "profile",
        "voice-restore",
        "--air",
        "on",
        "--restore",
        "--simulate",
        "restore-failure",
    ]);
    assert!(!ok, "restore-failure: {failed}");
    assert!(failed.contains("result=verified\n"));
    assert!(failed.contains("restore=failed step=graph recovery=restored\n"));
    assert!(failed.ends_with(
        "after: air=on direct-monitor=on rate=48000 quantum=64 ch2-to-ardour=off mic-in-guitar=off\n"
    ));

    let (ok, unplug) = simulate(&[
        "profile",
        "voice-restore",
        "--air",
        "on",
        "--restore",
        "--simulate",
        "restore-disconnect",
    ]);
    assert!(!ok, "restore-disconnect: {unplug}");
    assert!(unplug.contains("result=verified\n"));
    assert!(unplug.contains("restore=failed step=graph recovery=incomplete\n"));
    assert!(unplug.contains("\nafter: air=unknown direct-monitor=unknown "));

    let (ok, matched) = simulate(&[
        "profile",
        "voice-restore",
        "--air",
        "off",
        "--restore",
        "--simulate",
        "matched",
    ]);
    assert!(ok, "matched restore: {matched}");
    assert!(matched.contains("result=verified\n"));
    assert!(matched.contains("restore=verified\n"));
    assert!(!matched.contains("attempt "));

    let (ok, busy) = simulate(&[
        "profile",
        "voice-restore",
        "--air",
        "on",
        "--restore",
        "--simulate",
        "recording",
    ]);
    assert!(!ok, "busy switch skips restore: {busy}");
    assert!(busy.contains("result=busy\n"));
    assert!(!busy.contains("restore="));
}

#[test]
fn rejects_invalid_profile_names_flags_and_values() {
    for args in [
        vec!["profile", "unknown", "--simulate"],
        vec!["profile", "live-guitar", "--quantum", "32", "--simulate"],
        vec!["profile", "live-guitar", "--quantum"],
        vec!["profile", "live-guitar", "--air", "on", "--simulate"],
        vec!["profile", "live-guitar", "--restore", "--simulate"],
        vec!["profile", "live-guitar", "--simulate", "restore-busy"],
        vec!["profile", "di-recording", "--air", "on", "--simulate"],
        vec!["profile", "voice-restore", "--quantum", "128", "--simulate"],
        vec!["profile", "voice-restore", "--air", "maybe", "--simulate"],
        vec!["profile", "voice-restore", "--air"],
        vec![
            "profile",
            "voice-restore",
            "--restore",
            "--simulate",
            "typo",
        ],
        vec!["profile", "voice-restore", "--simulate", "restore-busy"],
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert_eq!(output.stdout, b"", "args: {args:?}");
        assert_ne!(output.stderr, b"", "args: {args:?}");
    }
}
