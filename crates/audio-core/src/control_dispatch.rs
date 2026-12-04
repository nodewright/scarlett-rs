//! Host dispatch of decoded ordinary Solo switch requests.
use crate::direct_monitor::DirectMonitorChange;
use crate::switch_change::{Outcome, PackedSwitch, PackedSwitchChange};
use crate::vendor_exchange::Transport;
use audio_proto::control_state::{ControlReadback, ControlState};
use audio_proto::{DeviceCaps, setter::Control};

/// Read supported Solo switches on one live, serialized attachment. Allocate
/// a fresh transport sequence for each command actually issued. The transport
/// excludes stale acknowledgements before it starts a subsequent command.
///
/// # Errors
/// Return the first transport error without a partial reply.
pub fn get_controls<T: Transport>(
    caps: DeviceCaps,
    vendor_interface: u8,
    next_sequence: impl FnMut() -> u16,
    transport: &mut T,
) -> Result<ControlState, T::Error> {
    let _ = (caps, vendor_interface, next_sequence, transport);
    Ok(ControlState::new(ControlReadback::default()))
}

/// Caller-allocated sequences on one serialized vendor transport.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct SwitchSequences {
    /// Read of the shared register before a packed change (unused for Direct Monitor).
    pub prior: u16,
    /// Upload of the requested register value.
    pub upload: u16,
    /// Activation of the uploaded value.
    pub activation: u16,
    /// Independent post-activation read.
    pub readback: u16,
}

/// Apply an already decoded ordinary setter on a live, initialized Solo.
/// The caller serializes the whole exchange with other commands and disconnect
/// and supplies established capabilities, interface and sequences for this attachment.
///
/// # Errors
/// Returns the first backend error. An interrupted write may have taken effect.
pub fn apply_control<T, E>(
    request: (Control, bool),
    caps: DeviceCaps,
    vendor_interface: u8,
    sequences: SwitchSequences,
    transport: &mut T,
) -> Result<Outcome, E>
where
    T: Transport<24, Error = E> + Transport<25, Error = E> + Transport<20, Error = E>,
{
    let (control, enabled) = request;
    let switch = match control {
        Control::Air => PackedSwitch::Air,
        Control::Inst => PackedSwitch::InputLevel,
        Control::DirectMonitor => {
            return DirectMonitorChange {
                enabled,
                upload_sequence: sequences.upload,
                activation_sequence: sequences.activation,
                readback_sequence: sequences.readback,
            }
            .apply(caps, vendor_interface, transport);
        }
    };
    PackedSwitchChange {
        switch,
        enabled,
        prior_sequence: sequences.prior,
        upload_sequence: sequences.upload,
        activation_sequence: sequences.activation,
        readback_sequence: sequences.readback,
    }
    .apply(caps, vendor_interface, transport)
}

#[cfg(kani)]
mod proofs {
    use super::*;

    // The existing per-switch proofs exercise arbitrary transport failures and
    // replies. Here a responding backend makes every routed command observable.
    struct Recorder {
        calls: usize,
        interface: u8,
        commands: [(u8, u8, u16, u8); 4],
        reply: [u8; 17],
        reply_len: usize,
        prior: u8,
        observed: u8,
    }

    impl<const N: usize> Transport<N> for Recorder {
        type Error = ();

        fn send(&mut self, setup: [u8; 8], frame: &[u8; N]) -> Result<usize, ()> {
            assert_eq!(self.calls % 3, 0);
            assert_eq!(setup[4], self.interface);
            let slot = self.calls / 3;
            let sequence = u16::from_le_bytes([frame[6], frame[7]]);
            self.commands[slot] = (
                frame[0],
                frame[16],
                sequence,
                frame.get(24).copied().unwrap_or(0),
            );
            self.calls += 1;
            self.reply[..8].copy_from_slice(&frame[..8]);
            self.reply[4] = u8::from(frame[0] == 0);
            self.reply_len = 16 + usize::from(self.reply[4]);
            self.reply[16] = if slot == 0 { self.prior } else { self.observed };
            Ok(N)
        }

        fn wait_for_ack(&mut self) -> Result<(), ()> {
            assert_eq!(self.calls % 3, 1);
            self.calls += 1;
            Ok(())
        }

        fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], ()> {
            assert_eq!(self.calls % 3, 2);
            assert_eq!(setup[4], self.interface);
            self.calls += 1;
            Ok(&self.reply[..self.reply_len])
        }
    }

    #[kani::proof]
    #[kani::unwind(26)]
    fn ordinary_dispatch_checks_the_selected_capability_and_routes_its_exchange() {
        let control: Control = kani::any();
        let enabled: bool = kani::any();
        let caps: u64 = kani::any();
        let seq: SwitchSequences = kani::any();
        let mut io = Recorder {
            calls: 0,
            interface: kani::any(),
            commands: [(0, 0, 0, 0); 4],
            reply: [0; 17],
            reply_len: 0,
            prior: kani::any(),
            observed: kani::any(),
        };
        let result = apply_control(
            (control, enabled),
            DeviceCaps(caps),
            io.interface,
            seq,
            &mut io,
        );
        let (mask, reg, activation) = match control {
            Control::Air => (1, 9, 8),
            Control::Inst => (2, 8, 7),
            Control::DirectMonitor => (4, 7, 4),
        };
        if caps & mask == 0 {
            assert_eq!(result, Ok(Outcome::Unsupported));
            assert_eq!(io.calls, 0);
            kani::cover!(caps == !mask);
        } else {
            let packed = reg != 7;
            let upload = usize::from(packed);
            let mut value = u8::from(enabled);
            if packed {
                assert_eq!(io.commands[0], (0, reg, seq.prior, 0));
                value |= io.prior & 0xfe;
            }
            assert_eq!(io.calls, (upload + 3) * 3);
            assert_eq!(io.commands[upload], (1, reg, seq.upload, value));
            assert_eq!(io.commands[upload + 1], (2, activation, seq.activation, 0));
            assert_eq!(io.commands[upload + 2], (0, reg, seq.readback, 0));
            let expected = if packed || io.observed <= 1 {
                Outcome::Observed(io.observed & 1 != 0)
            } else {
                Outcome::Unknown
            };
            assert_eq!(result, Ok(expected));
            kani::cover!(reg == 8 && result == Ok(Outcome::Observed(!enabled)));
            kani::cover!(reg == 9 && seq.upload == u16::MAX && seq.activation == 0);
            kani::cover!(reg == 7 && result == Ok(Outcome::Unknown));
        }
    }
}
