# ADR-015 — Verify and compensate live-guitar profile changes

**Accepted, 2026-12-07.** Applies to [SPEC-003 APP-01/03](../specs/SPEC-003-studio-workflows.md#live-guitar-switch--app-03) under [ADR-007](ADR-007-alsa-pipewire.md) and [ADR-014](ADR-014-solo-first-delivery.md).

The stock rig worked at 48 kHz / 128 frames with Input 2 in Inst mode and Direct Monitor off. A hardware setter and a graph change can fail independently. Neither an acknowledgement nor an unchanged command-line argument establishes the effective state.

**Decision.** Serialize observation, changes, final readback and recovery for one attachment. Return busy rather than stopping a take, waiting behind another switch or replaying a stale request. When everything already matches, a verified no-op is allowed during recording. On failure, reverse the attempted changes, including a failed setter that may have taken effect, and report the last observable state. Never apply recovery to a replacement attachment.

Start with an explicitly simulated Rust CLI and a fresh in-memory Solo/graph per invocation. Its switch owns the simulated attachment exclusively. The graph adapter owns the effective rate, quantum and the two relevant input routes; the device adapter owns the reversible Inst and Direct Monitor switches. No operation on this interface changes volume, pickup, effects, persistent storage mode or the transport state of a recording.

**Alternatives and recovery.** Forcibly quiescing a recording could lose a take. Blind retries or a success report after partial application could leave the mic in the guitar path. Instead the caller may start a new switch after resolving busy, device loss or incomplete restoration. Reverting the simulated client requires no hardware or ABI rollback. A future live adapter must establish attachment identity, serialization, recording admission and truthful readback at its actual system boundaries.
