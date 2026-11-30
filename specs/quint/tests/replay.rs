use audio_core::lifecycle::{Event, Lifecycle};
use std::{path::Path, process::Command};

fn event(action: &str) -> Event {
    match action {
        "probe" => Event::Probe,
        "ready" => Event::ProbeReady,
        "failed" => Event::ProbeFailed,
        "prepare" => Event::Prepare,
        "start" => Event::Start,
        "submit" => Event::Submit,
        "retire" => Event::Retire,
        "stop" => Event::Stop,
        "xrun" => Event::Xrun,
        "suspend" => Event::Suspend,
        "unplug" => Event::Disconnect,
        "releasePower" => Event::PowerReleased,
        "drained" => Event::Drained,
        "restored" => Event::Restored,
        "restoreFailed" => Event::RestoreFailed,
        other => panic!("unmapped model action: {other}"),
    }
}

#[test]
fn replay_ten_thousand_lifecycle_traces() {
    let model_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = Command::new("go")
        .current_dir(model_dir.join("../../tools/quality"))
        .args(["run", "./cmd/lifecycle-traces"])
        .arg(model_dir.join("driver_fsm.qnt"))
        .output()
        .expect("generate Quint ITF traces");
    assert!(
        output.status.success(),
        "trace generation failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let mut owner = Lifecycle::default();
    let mut traces = 0;
    for (index, line) in std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .enumerate()
    {
        let columns: Vec<_> = line.split('\t').collect();
        let [action, phase, refs, pending] = columns[..] else {
            panic!("malformed Quint trace row: {line}");
        };
        if action == "init" {
            owner = Lifecycle::default();
            traces += 1;
        } else {
            assert!(
                owner.apply(event(action)),
                "trace {traces}, row {index}: {action} rejected"
            );
        }
        assert_eq!(
            (
                format!("{:?}", owner.phase()),
                u16::from(owner.power_held()),
                owner.inflight()
            ),
            (
                phase.to_owned(),
                refs.parse().unwrap(),
                pending.parse().unwrap()
            ),
            "trace {traces}, row {index}: {action}"
        );
    }
    assert_eq!(traces, 10_000, "number of actual replayed initial states");
}
