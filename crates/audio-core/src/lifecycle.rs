//! Host-side stream lifecycle. This module neither submits USB requests nor calls runtime PM.

/// Internal lifecycle phases, not numeric telemetry ABI values.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Phase {
    /// No device resources are owned.
    #[default]
    Detached,
    /// Checking the device before exposing its streams.
    Probing,
    /// Available for an explicit prepare.
    Idle,
    /// Prepared with stream power held.
    Prepared,
    /// Accepting USB submissions.
    Running,
    /// Normal stop is draining.
    Stopping,
    /// Suspend is draining.
    Suspending,
    /// Quiescent, awaiting control restoration.
    Suspended,
    /// An xrun is draining.
    Recovering,
    /// Unplug superseded all other activity; callbacks may still be pending.
    Disconnecting,
    /// Restoring controls failed.
    Faulted,
}

/// Serialized events for one attachment. Resource events account for real ownership.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Event {
    /// Begin a new probe.
    Probe,
    /// Probe completed successfully.
    ProbeReady,
    /// Probe unwound without publishing a stream.
    ProbeFailed,
    /// Prepare succeeded and acquired the stream power reference.
    Prepare,
    /// ALSA explicitly requested start.
    Start,
    /// Reserve one request before handing it to USB.
    Submit,
    /// A reserved submission failed, completed or was synchronously canceled.
    Retire,
    /// ALSA requested a normal stop.
    Stop,
    /// A running stream experienced an xrun.
    Xrun,
    /// System suspend was requested.
    Suspend,
    /// The device disconnected.
    Disconnect,
    /// The owner released the stream power reference after the last retirement.
    PowerReleased,
    /// The driver finished quiescing.
    Drained,
    /// Resume completed, including restoring controls.
    Restored,
    /// Resume could not restore controls.
    RestoreFailed,
}

/// State of one device's serialized stream owner. The caller handles synchronization
/// and ensures each retirement corresponds to one outstanding reservation.
#[derive(Debug, Default, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Lifecycle {
    phase: Phase,
    power_held: bool,
    inflight: u16,
}

impl Lifecycle {
    /// Current internal phase.
    #[must_use]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Whether this stream owner holds its runtime-power reference.
    #[must_use]
    pub fn power_held(&self) -> bool {
        self.power_held
    }

    /// Number of reserved requests not yet retired.
    #[must_use]
    pub fn inflight(&self) -> u16 {
        self.inflight
    }

    /// Apply a single event. A rejected event leaves all state unchanged.
    #[must_use]
    pub fn apply(&mut self, event: Event) -> bool {
        use Phase::{
            Detached, Disconnecting, Faulted, Idle, Prepared, Probing, Recovering, Running,
            Stopping, Suspended, Suspending,
        };
        let quiet = self.inflight == 0 && !self.power_held;
        match (self.phase, event) {
            (Detached, Event::Probe) => self.phase = Probing,
            (Probing, Event::ProbeReady) | (Suspended, Event::Restored) => self.phase = Idle,
            (Probing, Event::ProbeFailed) => self.phase = Detached,
            (Idle, Event::Prepare) => {
                self.power_held = true;
                self.phase = Prepared;
            }
            (Prepared, Event::Start) => self.phase = Running,
            (Running, Event::Submit) if self.inflight < u16::MAX => self.inflight += 1,
            (_, Event::Retire) if self.inflight > 0 => self.inflight -= 1,
            (Prepared | Running, Event::Stop) => self.phase = Stopping,
            (Running, Event::Xrun) => self.phase = Recovering,
            (Idle | Prepared | Running | Stopping | Recovering, Event::Suspend) => {
                self.phase = Suspending;
            }
            (phase, Event::Disconnect) if !matches!(phase, Detached) => self.phase = Disconnecting,
            (Stopping | Suspending | Recovering | Disconnecting, Event::PowerReleased)
                if self.inflight == 0 && self.power_held =>
            {
                self.power_held = false;
            }
            (Stopping | Recovering, Event::Drained) if quiet => self.phase = Idle,
            (Suspending, Event::Drained) if quiet => self.phase = Suspended,
            (Disconnecting, Event::Drained) if quiet => self.phase = Detached,
            (Suspended, Event::RestoreFailed) => self.phase = Faulted,
            _ => return false,
        }
        true
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn valid(s: &Lifecycle) -> bool {
        match s.phase {
            Phase::Detached | Phase::Probing | Phase::Idle | Phase::Faulted | Phase::Suspended => {
                !s.power_held && s.inflight == 0
            }
            Phase::Prepared => s.power_held && s.inflight == 0,
            Phase::Running => s.power_held,
            _ => s.inflight == 0 || s.power_held,
        }
    }

    #[kani::proof]
    fn transitions_preserve_resources_and_quiescence() {
        kani::assert(valid(&Lifecycle::default()), "initial state is quiescent");
        let mut s: Lifecycle = kani::any();
        kani::assume(valid(&s));
        let (phase, power, n) = (s.phase, s.power_held, s.inflight);
        let event: Event = kani::any();
        let accepted = s.apply(event);
        kani::assert(valid(&s), "resource invariant is inductive");
        match event {
            Event::Submit => kani::assert(
                accepted == (phase == Phase::Running && n < u16::MAX),
                "admit a request exactly when running with counter capacity",
            ),
            Event::Retire => kani::assert(accepted == (n > 0), "retire exactly when nonempty"),
            Event::PowerReleased => kani::assert(
                accepted
                    == (power
                        && n == 0
                        && matches!(
                            phase,
                            Phase::Stopping
                                | Phase::Recovering
                                | Phase::Suspending
                                | Phase::Disconnecting
                        )),
                "release power only after the final retirement during drain",
            ),
            _ => {}
        }
        if !accepted {
            kani::assert(
                (phase, power, n) == (s.phase, s.power_held, s.inflight),
                "rejection preserves state",
            );
            return;
        }
        let expected = match event {
            Event::Submit => u32::from(n) + 1,
            Event::Retire => u32::from(n) - 1,
            _ => u32::from(n),
        };
        kani::assert(
            u32::from(s.inflight) == expected,
            "only submit and retire change the request count",
        );
        kani::assert(
            s.power_held
                == (matches!(event, Event::Prepare)
                    || (power && !matches!(event, Event::PowerReleased))),
            "no implicit PM acquire or release",
        );
        kani::assert(
            s.phase != Phase::Running
                || phase == Phase::Running
                || (phase == Phase::Prepared && matches!(event, Event::Start)),
            "explicit start required",
        );
        kani::assert(
            phase != Phase::Disconnecting
                || matches!(s.phase, Phase::Disconnecting | Phase::Detached),
            "unplug overrides pending destinations",
        );
        kani::cover!(
            phase == Phase::Disconnecting && n == u16::MAX && matches!(event, Event::Retire)
        );
        kani::cover!(phase == Phase::Recovering && s.phase == Phase::Idle);
    }
}
