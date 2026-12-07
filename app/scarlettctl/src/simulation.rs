//! Independent readback and injected adapter failures. No physical I/O.
use crate::profile::{Backend, Graph, LIVE_GRAPH, Observation, Setting};
use audio_proto::{CAP_DIRECT_MONITOR, CAP_INST_HIZ, DeviceCaps, control_state::ControlReadback};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) enum Fault {
    None,
    Route,
    IgnoreInst,
    RefuseRestore,
    Disconnect,
}

pub(crate) struct Solo {
    pub caps: DeviceCaps,
    pub recording: Option<bool>,
    pub controls: ControlReadback,
    pub graph: Graph,
    pub fault: Fault,
    pub attempts: Vec<Setting>,
    attached: bool,
}

impl Solo {
    pub fn ready() -> Self {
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
            attempts: Vec::new(),
            attached: true,
        }
    }

    pub fn scenario(name: &str) -> Option<Self> {
        let mut solo = Self::ready();
        match name {
            "ready" | "contended" => (),
            "matched" | "recording-matched" => {
                solo.controls.inst_enabled = Some(true);
                solo.controls.direct_monitor_enabled = Some(false);
                solo.graph = LIVE_GRAPH;
                solo.recording = Some(name == "recording-matched");
            }
            "recording" => solo.recording = Some(true),
            "recording-unknown" => solo.recording = None,
            "unsupported" => solo.caps = DeviceCaps(CAP_INST_HIZ),
            "unreadable" => solo.controls.inst_enabled = None,
            "ignored-write" => solo.fault = Fault::IgnoreInst,
            "disconnect" => solo.fault = Fault::Disconnect,
            "route-failure" | "rollback-failure" => {
                solo.controls.direct_monitor_enabled = Some(false);
                solo.fault = if name == "route-failure" {
                    Fault::Route
                } else {
                    Fault::RefuseRestore
                };
            }
            _ => return None,
        }
        Some(solo)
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
            Setting::Inst(true) if self.fault == Fault::IgnoreInst => return true,
            Setting::Inst(false) if self.fault == Fault::RefuseRestore => return false,
            Setting::Inst(on) => self.controls.inst_enabled = Some(on),
            Setting::DirectMonitor(on) => self.controls.direct_monitor_enabled = Some(on),
            Setting::Graph(graph) => {
                if graph == LIVE_GRAPH {
                    match self.fault {
                        Fault::Route | Fault::RefuseRestore => {
                            // Rate changed before routing failed. Undo must include the graph.
                            self.graph.rate = graph.rate;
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
