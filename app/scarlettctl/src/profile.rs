//! Musician profile transactions on one attachment and its reserved graph.
#[cfg(kani)]
use audio_proto::{CAP_DIRECT_MONITOR, CAP_INST_HIZ, CAP_MIC_AIR};
use audio_proto::{Capability, DeviceCaps};
use std::sync::{Mutex, TryLockError};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) enum Quantum {
    Q128,
    Q64,
}

impl Quantum {
    pub const fn frames(self) -> u32 {
        match self {
            Self::Q128 => 128,
            Self::Q64 => 64,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) enum Profile {
    LiveGuitar { quantum: Quantum },
    DiRecording { quantum: Quantum },
    VoiceRestore { air: bool },
}

impl Profile {
    pub const fn name(self) -> &'static str {
        match self {
            Self::LiveGuitar { .. } => "live-guitar",
            Self::DiRecording { .. } => "di-recording",
            Self::VoiceRestore { .. } => "voice-restore",
        }
    }

    #[cfg(kani)]
    pub const fn required_caps(self) -> u64 {
        match self {
            Self::LiveGuitar { .. } | Self::DiRecording { .. } => CAP_INST_HIZ | CAP_DIRECT_MONITOR,
            Self::VoiceRestore { .. } => CAP_MIC_AIR | CAP_DIRECT_MONITOR,
        }
    }

    pub const fn controls_air(self) -> bool {
        matches!(self, Self::VoiceRestore { .. })
    }

    pub const fn target_graph(self) -> Graph {
        match self {
            Self::LiveGuitar { quantum } | Self::DiRecording { quantum } => Graph {
                rate: 48_000,
                quantum: quantum.frames(),
                guitar_to_ardour: true,
                mic_in_guitar: false,
            },
            Self::VoiceRestore { .. } => Graph {
                rate: 48_000,
                quantum: 64,
                guitar_to_ardour: false,
                mic_in_guitar: false,
            },
        }
    }

    pub const fn target_settings(self) -> [Setting; 3] {
        match self {
            Self::LiveGuitar { .. } | Self::DiRecording { .. } => [
                Setting::Inst(true),
                Setting::DirectMonitor(false),
                Setting::Graph(self.target_graph()),
            ],
            Self::VoiceRestore { air } => [
                Setting::Air(air),
                Setting::DirectMonitor(true),
                Setting::Graph(self.target_graph()),
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) struct Graph {
    pub rate: u32,
    pub quantum: u32,
    pub guitar_to_ardour: bool,
    pub mic_in_guitar: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Setting {
    Air(bool),
    Inst(bool),
    DirectMonitor(bool),
    Graph(Graph),
}

impl Setting {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Air(_) => "air",
            Self::Inst(_) => "inst",
            Self::DirectMonitor(_) => "direct-monitor",
            Self::Graph(_) => "graph",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) struct Observation {
    pub air: Option<bool>,
    pub inst: Option<bool>,
    pub direct_monitor: Option<bool>,
    pub graph: Option<Graph>,
}

pub(crate) const LIVE_GRAPH: Graph = Graph {
    rate: 48_000,
    quantum: 128,
    guitar_to_ardour: true,
    mic_in_guitar: false,
};

impl Observation {
    pub(crate) fn settings_for(self, profile: Profile) -> Option<[Setting; 3]> {
        let primary = if profile.controls_air() {
            Setting::Air(self.air?)
        } else {
            Setting::Inst(self.inst?)
        };
        Some([
            primary,
            Setting::DirectMonitor(self.direct_monitor?),
            Setting::Graph(self.graph?),
        ])
    }

    fn confirms(self, setting: Setting) -> bool {
        match setting {
            Setting::Air(on) => self.air == Some(on),
            Setting::Inst(on) => self.inst == Some(on),
            Setting::DirectMonitor(on) => self.direct_monitor == Some(on),
            Setting::Graph(graph) => self.graph == Some(graph),
        }
    }

    pub(crate) fn matches_settings(self, target: [Setting; 3]) -> bool {
        self.confirms(target[0]) && self.confirms(target[1]) && self.confirms(target[2])
    }
}

/// One serialized attachment. A lost attachment must never address its replacement.
/// The lease covers recording admission, both types of write and independent reads.
pub(crate) trait Backend {
    fn capabilities(&self) -> DeviceCaps;
    /// `Some(false)` means recording has been excluded for the duration of this
    /// lease. A stopped clock or an unlocked sample is insufficient: return `None`.
    fn recording(&self) -> Option<bool>;
    fn observe(&self) -> Observation;
    /// An acknowledgement does not prove application; a refusal may follow a partial write.
    fn request(&mut self, setting: Setting) -> bool;
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Outcome {
    Verified {
        original: [Setting; 3],
        after: Observation,
    },
    Busy,
    Unsupported,
    Unavailable,
    Failed {
        step: &'static str,
        before: Observation,
        after: Observation,
    },
}

pub(crate) fn switch(backend: &Mutex<impl Backend>, profile: Profile) -> Outcome {
    lock_and_apply(backend, profile, profile.target_settings())
}

pub(crate) fn restore(
    backend: &Mutex<impl Backend>,
    profile: Profile,
    original: [Setting; 3],
) -> Outcome {
    lock_and_apply(backend, profile, original)
}

fn lock_and_apply(
    backend: &Mutex<impl Backend>,
    profile: Profile,
    target: [Setting; 3],
) -> Outcome {
    match backend.try_lock() {
        Ok(mut owner) => apply(&mut *owner, profile, target),
        Err(TryLockError::WouldBlock) => Outcome::Busy,
        Err(TryLockError::Poisoned(_)) => Outcome::Unavailable,
    }
}

fn supports_profile(caps: DeviceCaps, profile: Profile) -> bool {
    if profile.controls_air() {
        caps.supports(Capability::MicAir) && caps.supports(Capability::DirectMonitor)
    } else {
        caps.supports(Capability::InstHiZ) && caps.supports(Capability::DirectMonitor)
    }
}

fn apply(backend: &mut impl Backend, profile: Profile, target: [Setting; 3]) -> Outcome {
    if !supports_profile(backend.capabilities(), profile) {
        return Outcome::Unsupported;
    }
    let before = backend.observe();
    let Some(original) = before.settings_for(profile) else {
        return Outcome::Unavailable;
    };
    if before.matches_settings(target) {
        return Outcome::Verified {
            original,
            after: before,
        };
    }
    match backend.recording() {
        Some(false) => (),
        Some(true) => return Outcome::Busy,
        None => return Outcome::Unavailable,
    }

    let mut undo = [None; 3];
    let failed_step = 'apply: {
        for index in 0..3 {
            let goal = target[index];
            if goal != original[index] {
                // Journal before issuing the request: the failing write itself may need undo.
                undo[index] = Some(original[index]);
                if !backend.request(goal) || !backend.observe().confirms(goal) {
                    break 'apply goal.name();
                }
            }
        }
        let after = backend.observe();
        if after.matches_settings(target) {
            return Outcome::Verified { original, after };
        }
        "readback"
    };
    let mut index = 3;
    while index > 0 {
        index -= 1;
        if let Some(previous) = undo[index]
            && !backend.observe().confirms(previous)
        {
            backend.request(previous);
        }
    }
    Outcome::Failed {
        step: failed_step,
        before,
        after: backend.observe(),
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::simulation::{Fault, Solo};

    #[kani::proof]
    #[kani::unwind(6)]
    fn switch_respects_admission_and_verifies_the_complete_profile() {
        let profile: Profile = kani::any();
        let mut solo = Solo::ready_for(profile);
        solo.caps = DeviceCaps(kani::any());
        solo.controls = kani::any();
        solo.graph = kani::any();
        solo.recording = kani::any();
        let controls = solo.controls;
        let before = solo.observe();
        let target = profile.target_settings();
        let outcome = apply(&mut solo, profile, target);
        let required = profile.required_caps();
        let writes = solo.attempts.len();
        if solo.caps.0 & required != required {
            assert_eq!(outcome, Outcome::Unsupported);
            assert_eq!(writes, 0);
        } else if let Some(original) = before.settings_for(profile) {
            if !before.matches_settings(target) && solo.recording.is_none() {
                assert_eq!(outcome, Outcome::Unavailable);
                assert_eq!(writes, 0);
            } else if !before.matches_settings(target) && solo.recording == Some(true) {
                assert_eq!(outcome, Outcome::Busy);
                assert_eq!(writes, 0);
            } else {
                let Outcome::Verified {
                    original: reported_original,
                    after,
                } = outcome
                else {
                    panic!("expected verified outcome");
                };
                assert_eq!(reported_original, original);
                assert!(after.matches_settings(target));
                assert_eq!(solo.observe(), after);
                assert_eq!(
                    writes,
                    usize::from(original[0] != target[0])
                        + usize::from(original[1] != target[1])
                        + usize::from(original[2] != target[2])
                );
            }
        } else {
            assert_eq!(outcome, Outcome::Unavailable);
            assert_eq!(writes, 0);
        }
        assert_eq!(controls.msd_disabled, solo.controls.msd_disabled);
        if profile.controls_air() {
            assert_eq!(controls.inst_enabled, solo.controls.inst_enabled);
        } else {
            assert_eq!(controls.air_enabled, solo.controls.air_enabled);
        }
        kani::cover!(writes == 3 && !profile.controls_air());
        kani::cover!(writes == 3 && profile.controls_air());
        kani::cover!(
            solo.recording == Some(true)
                && matches!(outcome, Outcome::Verified { .. })
                && writes == 0
        );
        kani::cover!(
            solo.caps.0 & required == required
                && before.settings_for(profile).is_some()
                && solo.recording.is_none()
                && !before.matches_settings(target)
                && outcome == Outcome::Unavailable
                && writes == 0
        );
        kani::cover!(outcome == Outcome::Busy);
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn failed_switch_reports_observed_recovery_including_partial_graph_application() {
        let profile: Profile = kani::any();
        let mut solo = Solo::ready_for(profile);
        let target = profile.target_settings();
        if let Profile::VoiceRestore { air } = profile {
            solo.controls.air_enabled = Some(!air);
        } else {
            solo.controls.inst_enabled = Some(false);
        }
        solo.controls.direct_monitor_enabled = Some(kani::any());
        solo.graph = kani::any();
        solo.fault = kani::any();
        let graph = solo.graph;
        let before = solo.observe();
        let outcome = apply(&mut solo, profile, target);
        let expected_step = target[0].name();
        if solo.fault == Fault::IgnorePrimary {
            assert_eq!(
                outcome,
                Outcome::Failed {
                    step: expected_step,
                    before,
                    after: before
                }
            );
            assert_eq!(solo.observe(), before);
            assert_eq!(solo.attempts.len(), 1);
        } else if solo.fault == Fault::None || graph == profile.target_graph() {
            let Outcome::Verified { after, .. } = outcome else {
                panic!("expected verified outcome");
            };
            assert!(after.matches_settings(target));
            assert_eq!(solo.observe(), after);
        } else {
            let after = solo.observe();
            assert_eq!(
                outcome,
                Outcome::Failed {
                    step: "graph",
                    before,
                    after
                }
            );
            assert_eq!(after.graph, Some(graph));
            match solo.fault {
                Fault::Route => assert_eq!(after, before),
                Fault::RefuseRestore => {
                    assert!(after.confirms(target[0]));
                    assert_eq!(after.direct_monitor, before.direct_monitor);
                }
                Fault::Disconnect => {
                    assert_eq!(after.air, None);
                    assert_eq!(after.inst, None);
                    assert_eq!(after.direct_monitor, None);
                    assert!(
                        Observation {
                            air: solo.controls.air_enabled,
                            inst: solo.controls.inst_enabled,
                            direct_monitor: solo.controls.direct_monitor_enabled,
                            graph: Some(solo.graph),
                        }
                        .confirms(target[0])
                    );
                }
                _ => unreachable!(),
            }
            kani::cover!(
                solo.fault == Fault::Route && graph != profile.target_graph() && after == before
            );
            kani::cover!(solo.fault == Fault::RefuseRestore && after != before);
            kani::cover!(solo.fault == Fault::Disconnect && after.direct_monitor.is_none());
        }
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn voice_restore_roundtrip_restores_prior_reversible_state() {
        let air: bool = kani::any();
        let profile = Profile::VoiceRestore { air };
        let mut solo = Solo::ready_for(profile);
        solo.controls.air_enabled = Some(kani::any());
        solo.controls.direct_monitor_enabled = Some(kani::any());
        solo.graph = kani::any();
        let initial_controls = solo.controls;
        let before = solo.observe();
        let target = profile.target_settings();

        let Outcome::Verified { original, after } = apply(&mut solo, profile, target) else {
            panic!("ready VoiceRestore switch must verify");
        };
        assert!(after.matches_settings(target));

        let switch_writes = solo.attempts.len();
        solo.recording = kani::any();
        let restore_outcome = apply(&mut solo, profile, original);
        let restore_writes = solo.attempts.len() - switch_writes;
        if after.matches_settings(original) {
            assert!(matches!(restore_outcome, Outcome::Verified { .. }));
            assert_eq!(restore_writes, 0);
            assert_eq!(solo.observe(), before);
        } else if solo.recording.is_none() {
            assert_eq!(restore_outcome, Outcome::Unavailable);
            assert_eq!(restore_writes, 0);
            assert_eq!(solo.observe(), after);
        } else if solo.recording == Some(true) {
            assert_eq!(restore_outcome, Outcome::Busy);
            assert_eq!(restore_writes, 0);
            assert_eq!(solo.observe(), after);
        } else {
            let Outcome::Verified {
                after: restored, ..
            } = restore_outcome
            else {
                panic!("idle VoiceRestore restore must verify");
            };
            assert_eq!(restored, before);
            assert_eq!(solo.observe(), before);
            assert_eq!(restore_writes, switch_writes);
        }
        assert_eq!(solo.controls.msd_disabled, initial_controls.msd_disabled);
        assert_eq!(solo.controls.inst_enabled, initial_controls.inst_enabled);
        kani::cover!(switch_writes == 3 && restore_writes == 3);
        kani::cover!(switch_writes == 0 && restore_writes == 0);
        kani::cover!(restore_outcome == Outcome::Busy);
        kani::cover!(restore_outcome == Outcome::Unavailable);
    }
}
