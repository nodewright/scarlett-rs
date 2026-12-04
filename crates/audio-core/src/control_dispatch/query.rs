use crate::solo_control::{ConfigItem, ConfigRead};
use crate::vendor_exchange::Transport;
use audio_proto::control_state::{ControlReadback, ControlState};
use audio_proto::{Capability, DeviceCaps};

/// Read supported Solo switches on one live, serialized attachment. Allocate
/// a fresh transport sequence for each command actually issued. The transport
/// excludes stale acknowledgements before it starts a subsequent command.
/// A skipped or unverified field is unavailable. The four observations are
/// sequential; their values need not have existed at the same instant.
///
/// # Errors
/// Return the first transport error without a partial reply.
pub fn get_controls<T: Transport>(
    caps: DeviceCaps,
    vendor_interface: u8,
    mut next_sequence: impl FnMut() -> u16,
    transport: &mut T,
) -> Result<ControlState, T::Error> {
    let mut read = |capability, item| {
        if !caps.supports(capability) {
            return Ok(None);
        }
        ConfigRead {
            item,
            sequence: next_sequence(),
        }
        .read_switch(vendor_interface, transport)
    };
    Ok(ControlState::new(ControlReadback {
        air_enabled: read(Capability::MicAir, ConfigItem::Air)?,
        inst_enabled: read(Capability::InstHiZ, ConfigItem::InputLevel)?,
        direct_monitor_enabled: read(Capability::DirectMonitor, ConfigItem::DirectMonitor)?,
        msd_disabled: read(Capability::MsdModeLock, ConfigItem::Msd)?.map(|enabled| !enabled),
    }))
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq, kani::Arbitrary)]
    enum Completion {
        Matched,
        Stale,
        ShortOut,
        SendError,
        AckError,
        ReceiveError,
    }

    struct Recorder {
        interface: u8,
        sequences: [u16; 4],
        values: [u8; 4],
        outcomes: [Completion; 4],
        error: u8,
        registers: [u8; 4],
        issued: usize,
        calls: usize,
        reply: [u8; 17],
    }

    impl Transport for Recorder {
        type Error = u8;

        fn send(&mut self, setup: [u8; 8], frame: &[u8; 24]) -> Result<usize, u8> {
            let i = self.issued;
            let [lo, hi] = self.sequences[i].to_le_bytes();
            let register = frame[16];
            assert_eq!(setup, [0x21, 2, 0, 0, self.interface, 0, 24, 0]);
            assert_eq!(
                frame,
                &[
                    0, 0, 128, 0, 8, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0, register, 0, 0, 0, 1, 0, 0,
                    0
                ]
            );
            self.registers[i] = register;
            self.issued += 1;
            self.calls += 1;
            self.reply = [
                0,
                0,
                128,
                0,
                1,
                0,
                lo,
                hi,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                self.values[i],
            ];
            match self.outcomes[i] {
                Completion::SendError => Err(self.error),
                Completion::ShortOut => Ok(23),
                _ => Ok(24),
            }
        }

        fn wait_for_ack(&mut self) -> Result<(), u8> {
            self.calls += 1;
            if self.outcomes[self.issued - 1] == Completion::AckError {
                Err(self.error)
            } else {
                Ok(())
            }
        }

        fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
            self.calls += 1;
            assert_eq!(setup, [0xa1, 3, 0, 0, self.interface, 0, 17, 0]);
            match self.outcomes[self.issued - 1] {
                Completion::ReceiveError => Err(self.error),
                Completion::Stale => {
                    self.reply[6] ^= 1;
                    Ok(&self.reply)
                }
                _ => Ok(&self.reply),
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(25)]
    fn control_query_issues_only_supported_reads_and_reports_observed_polarities() {
        use Completion::{AckError, Matched, ReceiveError, SendError, ShortOut, Stale};
        let caps: u64 = kani::any();
        let sequences: [u16; 4] = kani::any();
        let mut io = Recorder {
            sequences,
            interface: kani::any(),
            values: kani::any(),
            outcomes: kani::any(),
            error: kani::any(),
            registers: [0; 4],
            issued: 0,
            calls: 0,
            reply: [0; 17],
        };
        let mut allocated = 0;
        let wire = get_controls(
            DeviceCaps(caps),
            io.interface,
            || {
                let sequence = sequences[allocated];
                allocated += 1;
                sequence
            },
            &mut io,
        );
        let (mut verified, mut values) = (0_u8, 0_u8);
        let (mut issued, mut calls) = (0, 0);
        let mut error = None;
        for (bit, register) in [(1_u8, 9), (2, 8), (4, 7), (8, 4)] {
            if caps & u64::from(bit) == 0 {
                continue;
            }
            assert_eq!(io.registers[issued], register);
            let completion = io.outcomes[issued];
            let raw = io.values[issued];
            issued += 1;
            calls += match completion {
                SendError | ShortOut => 1,
                AckError => 2,
                ReceiveError | Stale | Matched => 3,
            };
            if matches!(completion, SendError | AckError | ReceiveError) {
                error = Some(io.error);
                break;
            }
            if completion == Matched && (bit <= 2 || raw <= 1) {
                verified |= bit;
                if (bit == 8 && raw == 0) || (bit != 8 && raw & 1 != 0) {
                    values |= bit;
                }
            }
        }
        assert_eq!((allocated, io.issued, io.calls), (issued, issued, calls));
        assert_eq!(wire.as_ref().err().copied(), error);
        if let Ok(state) = wire {
            assert_eq!(
                &state.as_bytes()[16..24],
                &[verified, 0, 0, 0, values, 0, 0, 0]
            );
            kani::cover!(verified == 11 && values == 10);
            kani::cover!(caps == !15_u64 && issued == 0);
            kani::cover!(io.outcomes[0] == Stale && verified == 8);
        }
        kani::cover!(error.is_some() && issued == 4);
    }
}
