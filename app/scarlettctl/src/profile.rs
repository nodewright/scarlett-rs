//! A live-guitar switch on one attachment and its reserved graph.
use audio_proto::{Capability, DeviceCaps};
use std::sync::{Mutex, TryLockError};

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
    Inst(bool),
    DirectMonitor(bool),
    Graph(Graph),
}

impl Setting {
    pub fn name(self) -> &'static str {
        match self {
            Self::Inst(_) => "inst",
            Self::DirectMonitor(_) => "direct-monitor",
            Self::Graph(_) => "graph",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) struct Observation {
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

const LIVE: Observation = Observation {
    inst: Some(true),
    direct_monitor: Some(false),
    graph: Some(LIVE_GRAPH),
};

const TARGET: [Setting; 3] = [
    Setting::Inst(true),
    Setting::DirectMonitor(false),
    Setting::Graph(LIVE_GRAPH),
];

impl Observation {
    fn settings(self) -> Option<[Setting; 3]> {
        Some([
            Setting::Inst(self.inst?),
            Setting::DirectMonitor(self.direct_monitor?),
            Setting::Graph(self.graph?),
        ])
    }

    fn confirms(self, setting: Setting) -> bool {
        match setting {
            Setting::Inst(on) => self.inst == Some(on),
            Setting::DirectMonitor(on) => self.direct_monitor == Some(on),
            Setting::Graph(graph) => self.graph == Some(graph),
        }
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
    Verified(Observation),
    Busy,
    Unsupported,
    Unavailable,
    Failed {
        step: &'static str,
        before: Observation,
        after: Observation,
    },
}

pub(crate) fn switch(backend: &Mutex<impl Backend>) -> Outcome {
    match backend.try_lock() {
        Ok(mut owner) => apply(&mut *owner),
        Err(TryLockError::WouldBlock) => Outcome::Busy,
        Err(TryLockError::Poisoned(_)) => Outcome::Unavailable,
    }
}

fn apply(backend: &mut impl Backend) -> Outcome {
    let caps = backend.capabilities();
    if !caps.supports(Capability::InstHiZ) || !caps.supports(Capability::DirectMonitor) {
        return Outcome::Unsupported;
    }
    let before = backend.observe();
    let Some(original) = before.settings() else {
        return Outcome::Unavailable;
    };
    if before == LIVE {
        return Outcome::Verified(before);
    }
    match backend.recording() {
        Some(false) => (),
        Some(true) => return Outcome::Busy,
        None => return Outcome::Unavailable,
    }

    let mut undo = [None; 3];
    let failed_step = 'apply: {
        for (index, target) in TARGET.into_iter().enumerate() {
            if target != original[index] {
                // Journal before issuing the request: the failing write itself may need undo.
                undo[index] = Some(original[index]);
                if !backend.request(target) || !backend.observe().confirms(target) {
                    break 'apply target.name();
                }
            }
        }
        let after = backend.observe();
        if after == LIVE {
            return Outcome::Verified(after);
        }
        "readback"
    };
    for previous in undo.into_iter().rev().flatten() {
        if !backend.observe().confirms(previous) {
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
    use audio_proto::{CAP_DIRECT_MONITOR, CAP_INST_HIZ};

    #[kani::proof]
    #[kani::unwind(9)]
    fn switch_respects_admission_and_verifies_the_complete_profile() {
        let mut solo = Solo::ready();
        solo.caps = DeviceCaps(kani::any());
        solo.controls = kani::any();
        solo.graph = kani::any();
        solo.recording = kani::any();
        let controls = solo.controls;
        let before = solo.observe();
        let outcome = apply(&mut solo);
        let required = CAP_INST_HIZ | CAP_DIRECT_MONITOR;
        let target = Observation {
            inst: Some(true),
            direct_monitor: Some(false),
            graph: Some(Graph {
                rate: 48_000,
                quantum: 128,
                guitar_to_ardour: true,
                mic_in_guitar: false,
            }),
        };
        let writes = solo.attempts.len();
        if solo.caps.0 & required != required {
            assert_eq!(outcome, Outcome::Unsupported);
            assert_eq!(writes, 0);
        } else if before.inst.is_none() || before.direct_monitor.is_none() {
            assert_eq!(outcome, Outcome::Unavailable);
            assert_eq!(writes, 0);
        } else if before != target && solo.recording.is_none() {
            assert_eq!(outcome, Outcome::Unavailable);
            assert_eq!(writes, 0);
        } else if before != target && solo.recording == Some(true) {
            assert_eq!(outcome, Outcome::Busy);
            assert_eq!(writes, 0);
        } else {
            assert_eq!(outcome, Outcome::Verified(target));
            assert_eq!(solo.observe(), target);
            assert_eq!(
                writes,
                usize::from(before.inst != target.inst)
                    + usize::from(before.direct_monitor != target.direct_monitor)
                    + usize::from(before.graph != target.graph)
            );
        }
        assert_eq!(controls.msd_disabled, solo.controls.msd_disabled);
        assert_eq!(controls.air_enabled, solo.controls.air_enabled);
        kani::cover!(writes == 3);
        kani::cover!(
            solo.recording == Some(true) && outcome == Outcome::Verified(target) && writes == 0
        );
        kani::cover!(
            solo.caps.0 & required == required
                && before.settings().is_some()
                && solo.recording.is_none()
                && before != target
                && outcome == Outcome::Unavailable
                && writes == 0
        );
        kani::cover!(outcome == Outcome::Busy);
    }

    #[kani::proof]
    #[kani::unwind(9)]
    fn failed_switch_reports_observed_recovery_including_partial_graph_application() {
        let mut solo = Solo::ready();
        solo.controls.direct_monitor_enabled = Some(kani::any());
        solo.graph = kani::any();
        solo.fault = kani::any();
        let graph = solo.graph;
        let before = solo.observe();
        let outcome = apply(&mut solo);
        if solo.fault == Fault::IgnoreInst {
            assert_eq!(
                outcome,
                Outcome::Failed {
                    step: "inst",
                    before,
                    after: before
                }
            );
            assert_eq!(solo.observe(), before);
            assert_eq!(solo.attempts.len(), 1);
        } else if solo.fault == Fault::None || graph == LIVE_GRAPH {
            assert_eq!(outcome, Outcome::Verified(LIVE));
            assert_eq!(solo.observe(), LIVE);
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
                    assert_eq!(after.inst, Some(true));
                    assert_eq!(after.direct_monitor, before.direct_monitor);
                }
                Fault::Disconnect => {
                    assert_eq!(after.inst, None);
                    assert_eq!(after.direct_monitor, None);
                    assert_eq!(solo.controls.inst_enabled, Some(true));
                }
                _ => unreachable!(),
            }
            kani::cover!(solo.fault == Fault::Route && graph.rate != 48_000 && after == before);
            kani::cover!(solo.fault == Fault::RefuseRestore && after != before);
            kani::cover!(solo.fault == Fault::Disconnect && after.inst.is_none());
        }
    }
}
