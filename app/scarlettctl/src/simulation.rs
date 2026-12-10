//! Independent readback and injected adapter failures. No physical I/O.
use crate::profile::{Backend, Graph, LIVE_GRAPH, Observation, Profile, Setting};
use audio_proto::{
    CAP_DIRECT_MONITOR, CAP_INST_HIZ, CAP_MIC_AIR, DeviceCaps, control_state::ControlReadback,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) enum Fault {
    None,
    Route,
    IgnorePrimary,
    RefuseRestore,
    Disconnect,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RestoreRecording {
    Unchanged,
    Busy,
    Unknown,
}

pub(crate) struct Solo {
    pub caps: DeviceCaps,
    pub recording: Option<bool>,
    pub controls: ControlReadback,
    pub graph: Graph,
    pub fault: Fault,
    pub attempts: Vec<Setting>,
    attached: bool,
    target_primary: Setting,
    target_graph: Graph,
    restore_recording: RestoreRecording,
    restore_fault: Option<Fault>,
}

impl Solo {
    pub fn ready_for(profile: Profile) -> Self {
        let target = profile.target_settings();
        if profile.controls_air() {
            Self {
                caps: DeviceCaps(CAP_MIC_AIR | CAP_INST_HIZ | CAP_DIRECT_MONITOR),
                recording: Some(false),
                controls: ControlReadback {
                    air_enabled: Some(false),
                    inst_enabled: Some(true),
                    direct_monitor_enabled: Some(false),
                    msd_disabled: Some(true),
                },
                graph: LIVE_GRAPH,
                fault: Fault::None,
                attempts: Vec::with_capacity(8),
                attached: true,
                target_primary: target[0],
                target_graph: profile.target_graph(),
                restore_recording: RestoreRecording::Unchanged,
                restore_fault: None,
            }
        } else {
            Self {
                caps: DeviceCaps(CAP_INST_HIZ | CAP_DIRECT_MONITOR),
                recording: Some(false),
                controls: ControlReadback {
                    air_enabled: Some(false),
                    inst_enabled: Some(false),
                    direct_monitor_enabled: Some(true),
                    msd_disabled: Some(true),
                },
                graph: Graph {
                    rate: 44_100,
                    quantum: 256,
                    guitar_to_ardour: false,
                    mic_in_guitar: true,
                },
                fault: Fault::None,
                attempts: Vec::with_capacity(8),
                attached: true,
                target_primary: target[0],
                target_graph: profile.target_graph(),
                restore_recording: RestoreRecording::Unchanged,
                restore_fault: None,
            }
        }
    }

    pub fn scenario_for(profile: Profile, name: &str, restore: bool) -> Option<Self> {
        let mut solo = Self::ready_for(profile);
        match (profile, name) {
            (_, "ready" | "contended") => (),
            (Profile::VoiceRestore { air }, "matched" | "recording-matched") => {
                solo.controls.air_enabled = Some(air);
                solo.controls.direct_monitor_enabled = Some(true);
                solo.graph = profile.target_graph();
                solo.recording = Some(name == "recording-matched");
            }
            (_, "matched" | "recording-matched") => {
                solo.controls.inst_enabled = Some(true);
                solo.controls.direct_monitor_enabled = Some(false);
                solo.graph = profile.target_graph();
                solo.recording = Some(name == "recording-matched");
            }
            (_, "recording") => solo.recording = Some(true),
            (_, "recording-unknown") => solo.recording = None,
            (Profile::VoiceRestore { .. }, "unsupported") => {
                solo.caps = DeviceCaps(CAP_INST_HIZ | CAP_DIRECT_MONITOR);
            }
            (_, "unsupported") => solo.caps = DeviceCaps(CAP_INST_HIZ),
            (Profile::VoiceRestore { .. }, "unreadable") => solo.controls.air_enabled = None,
            (_, "unreadable") => solo.controls.inst_enabled = None,
            (Profile::VoiceRestore { air }, "ignored-write") => {
                solo.controls.air_enabled = Some(!air);
                solo.fault = Fault::IgnorePrimary;
            }
            (_, "ignored-write") => solo.fault = Fault::IgnorePrimary,
            (_, "disconnect") => solo.fault = Fault::Disconnect,
            (Profile::VoiceRestore { air }, "route-failure" | "rollback-failure") => {
                solo.controls.air_enabled = Some(!air);
                solo.controls.direct_monitor_enabled = Some(true);
                solo.fault = if name == "route-failure" {
                    Fault::Route
                } else {
                    Fault::RefuseRestore
                };
            }
            (_, "route-failure" | "rollback-failure") => {
                solo.controls.direct_monitor_enabled = Some(false);
                solo.fault = if name == "route-failure" {
                    Fault::Route
                } else {
                    Fault::RefuseRestore
                };
            }
            (Profile::VoiceRestore { .. }, "restore-busy") if restore => {
                solo.restore_recording = RestoreRecording::Busy;
            }
            (Profile::VoiceRestore { .. }, "restore-unknown") if restore => {
                solo.restore_recording = RestoreRecording::Unknown;
            }
            (Profile::VoiceRestore { .. }, "restore-failure") if restore => {
                solo.restore_fault = Some(Fault::Route);
            }
            (Profile::VoiceRestore { .. }, "restore-disconnect") if restore => {
                solo.restore_fault = Some(Fault::Disconnect);
            }
            _ => return None,
        }
        Some(solo)
    }

    pub fn begin_restore(&mut self, original: [Setting; 3]) {
        self.target_primary = original[0];
        if let Setting::Graph(graph) = original[2] {
            self.target_graph = graph;
        }
        self.recording = match self.restore_recording {
            RestoreRecording::Unchanged => self.recording,
            RestoreRecording::Busy => Some(true),
            RestoreRecording::Unknown => None,
        };
        self.fault = self.restore_fault.unwrap_or(Fault::None);
    }
}

impl Backend for Solo {
    fn capabilities(&self) -> DeviceCaps {
        self.caps
    }

    fn recording(&self) -> Option<bool> {
        self.recording
    }

    fn observe(&self) -> Observation {
        Observation {
            air: self.controls.air_enabled.filter(|_| self.attached),
            inst: self.controls.inst_enabled.filter(|_| self.attached),
            direct_monitor: self
                .controls
                .direct_monitor_enabled
                .filter(|_| self.attached),
            graph: Some(self.graph),
        }
    }

    fn request(&mut self, setting: Setting) -> bool {
        self.attempts.push(setting);
        if !self.attached {
            return false;
        }
        match setting {
            Setting::Air(on) | Setting::Inst(on) => {
                if setting == self.target_primary && self.fault == Fault::IgnorePrimary {
                    return true;
                }
                if setting != self.target_primary && self.fault == Fault::RefuseRestore {
                    return false;
                }
                if matches!(setting, Setting::Air(_)) {
                    self.controls.air_enabled = Some(on);
                } else {
                    self.controls.inst_enabled = Some(on);
                }
            }
            Setting::DirectMonitor(on) => self.controls.direct_monitor_enabled = Some(on),
            Setting::Graph(graph) => {
                if graph == self.target_graph {
                    match self.fault {
                        Fault::Route | Fault::RefuseRestore => {
                            // Rate/quantum changed before routing failed. Undo must include the graph.
                            self.graph.rate = graph.rate;
                            self.graph.quantum = graph.quantum;
                            return false;
                        }
                        Fault::Disconnect => {
                            self.attached = false;
                            return false;
                        }
                        _ => (),
                    }
                }
                self.graph = graph;
            }
        }
        true
    }
}
