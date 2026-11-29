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
    pub fn apply(&mut self, _event: Event) -> bool {
        false
    }
}
