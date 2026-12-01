use Event::{
    Disconnect, Drained, PowerReleased, Prepare, Probe, ProbeFailed, ProbeReady, RestoreFailed,
    Restored, Retire, Start, Stop, Submit, Suspend, Xrun,
};
use audio_core::lifecycle::{Event, Lifecycle, Phase};

fn apply(state: &mut Lifecycle, events: &[Event]) {
    for &event in events {
        assert!(state.apply(event), "{event:?} rejected in {state:?}");
    }
}

fn snapshot(state: &Lifecycle) -> (Phase, bool, u16) {
    (state.phase(), state.power_held(), state.inflight())
}

fn reject(state: &mut Lifecycle, event: Event) {
    let before = snapshot(state);
    assert!(!state.apply(event));
    assert_eq!(snapshot(state), before);
}

#[test]
fn unplug_preserves_resources_until_the_last_retirement_and_power_release() {
    let mut state = Lifecycle::default();
    let accepted = [
        Probe, ProbeReady, Prepare, Start, Submit, Submit, Xrun, Disconnect,
    ]
    .into_iter()
    .all(|event| state.apply(event));
    assert_eq!(
        (accepted, snapshot(&state)),
        (true, (Phase::Disconnecting, true, 2)),
        "unplug must retain both in-flight requests and stream power"
    );
    for event in [Submit, Drained, PowerReleased, Restored, Start] {
        reject(&mut state, event);
    }
    apply(&mut state, &[Retire, Disconnect, Retire]);
    reject(&mut state, Drained);
    reject(&mut state, Retire);
    apply(&mut state, &[PowerReleased, Drained]);
    assert_eq!(snapshot(&state), (Phase::Detached, false, 0));
}

#[test]
fn stop_xrun_and_suspend_require_a_new_prepare_and_start() {
    for reason in [Stop, Xrun, Suspend] {
        let mut state = Lifecycle::default();
        apply(
            &mut state,
            &[Probe, ProbeReady, Prepare, Start, Submit, reason],
        );
        reject(&mut state, Submit);
        apply(&mut state, &[Retire, PowerReleased, Drained]);
        if state.phase() == Phase::Suspended {
            reject(&mut state, Start);
            apply(&mut state, &[Restored]);
        }
        assert_eq!(snapshot(&state), (Phase::Idle, false, 0));
        reject(&mut state, Start);
        apply(&mut state, &[Prepare, Start]);
    }
}

#[test]
fn failed_probe_and_failed_restore_can_detach_without_stream_resources() {
    let mut state = Lifecycle::default();
    apply(&mut state, &[Probe, ProbeFailed]);
    assert_eq!(snapshot(&state), (Phase::Detached, false, 0));
    apply(
        &mut state,
        &[Probe, ProbeReady, Suspend, Drained, RestoreFailed],
    );
    assert_eq!(snapshot(&state), (Phase::Faulted, false, 0));
    reject(&mut state, Prepare);
    apply(&mut state, &[Disconnect, Drained]);
    assert_eq!(snapshot(&state), (Phase::Detached, false, 0));
}

#[test]
fn each_drain_can_retire_a_full_request_counter() {
    for (reason, destination) in [
        (Stop, Phase::Idle),
        (Xrun, Phase::Idle),
        (Suspend, Phase::Suspended),
        (Disconnect, Phase::Detached),
    ] {
        let mut state = Lifecycle::default();
        apply(&mut state, &[Probe, ProbeReady, Prepare, Start]);
        for _ in 0..u16::MAX {
            assert!(state.apply(Submit));
        }
        assert_eq!(state.inflight(), u16::MAX);
        reject(&mut state, Submit);
        apply(&mut state, &[reason]);
        for pending in (1..=u16::MAX).rev() {
            assert!(state.apply(Retire), "{reason:?} stalled at {pending}");
            assert_eq!(state.inflight(), pending - 1);
        }
        apply(&mut state, &[PowerReleased, Drained]);
        assert_eq!(snapshot(&state), (destination, false, 0));
    }
}
