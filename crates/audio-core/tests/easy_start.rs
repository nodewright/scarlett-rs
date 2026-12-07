use audio_core::easy_start::{Action, Backend, Outcome, Profile, handle};
use audio_proto::{CAP_MSD_MODE_LOCK, DeviceCaps};
use std::collections::VecDeque;

#[derive(Debug, Eq, PartialEq)]
enum Call {
    Read,
    Disable,
}

struct Recorder {
    caps: Option<DeviceCaps>,
    reads: VecDeque<Option<bool>>,
    write: Result<(), &'static str>,
    calls: Vec<Call>,
}

impl Recorder {
    fn new(reads: impl IntoIterator<Item = Option<bool>>) -> Self {
        Self {
            caps: Some(DeviceCaps(CAP_MSD_MODE_LOCK | (1 << 63))),
            reads: reads.into_iter().collect(),
            write: Ok(()),
            calls: Vec::new(),
        }
    }
}

impl Backend for Recorder {
    type Error = &'static str;

    fn capabilities(&self) -> Option<DeviceCaps> {
        self.caps
    }

    fn read_enabled(&mut self) -> Option<bool> {
        self.calls.push(Call::Read);
        self.reads.pop_front().expect("unexpected MSD read")
    }

    fn disable_persistently(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Disable);
        self.write
    }
}

#[test]
fn confirmed_disable_reports_the_independent_readback() {
    for after in [Some(false), Some(true), None] {
        let mut backend = Recorder::new([Some(true), after]);
        let result = handle(Action::ConfirmDisable, &mut backend);
        assert_eq!(
            backend.calls,
            [Call::Read, Call::Disable, Call::Read],
            "confirmed setup must read, request one disable, then read independently"
        );
        assert_eq!(
            result,
            Ok(after.map_or(Outcome::Unknown, |enabled| Outcome::Observed { enabled }))
        );
    }
}

#[test]
fn probe_and_each_profile_only_observe() {
    for action in [
        Action::Probe,
        Action::SelectProfile(Profile::Rocksmith2014),
        Action::SelectProfile(Profile::GuitarRigDaw),
        Action::SelectProfile(Profile::VoiceStreaming),
        Action::SelectProfile(Profile::LiveGuitar),
        Action::SelectProfile(Profile::DiRecording),
        Action::SelectProfile(Profile::VoiceRestore),
    ] {
        for state in [Some(true), Some(false), None] {
            let mut backend = Recorder::new([state]);
            assert_eq!(
                handle(action, &mut backend),
                Ok(state.map_or(Outcome::Unknown, |enabled| Outcome::Observed { enabled }))
            );
            assert_eq!(backend.calls, [Call::Read]);
        }
    }
}

#[test]
fn cancelled_unknown_or_unsupported_setup_issues_no_device_command() {
    let mut backend = Recorder::new([]);
    assert_eq!(
        handle(Action::CancelSetup, &mut backend),
        Ok(Outcome::Cancelled)
    );
    for (caps, expected) in [
        (None, Outcome::Unknown),
        (Some(DeviceCaps(1 << 63)), Outcome::Unsupported),
    ] {
        backend.caps = caps;
        assert_eq!(handle(Action::ConfirmDisable, &mut backend), Ok(expected));
    }
    assert_eq!(backend.calls, []);
}

#[test]
fn unknown_or_already_disabled_state_is_never_written() {
    for (before, expected) in [
        (None, Outcome::Unknown),
        (Some(false), Outcome::Observed { enabled: false }),
    ] {
        let mut backend = Recorder::new([before]);
        assert_eq!(handle(Action::ConfirmDisable, &mut backend), Ok(expected));
        assert_eq!(backend.calls, [Call::Read]);
    }
}

#[test]
fn a_failed_disable_is_reported_without_retry_or_claim_of_state() {
    let mut backend = Recorder::new([Some(true)]);
    backend.write = Err("disconnected");
    assert_eq!(
        handle(Action::ConfirmDisable, &mut backend),
        Err("disconnected")
    );
    assert_eq!(backend.calls, [Call::Read, Call::Disable]);
}
