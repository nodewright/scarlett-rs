# ADR-003 — Keep the Solo’s stock firmware

**Accepted** · [Source history](../architecture.md#sources-and-precedence)

Use UAC2 and host-side vendor controls. Do not reverse-engineer or replace the XMOS firmware. An all-Rust firmware rewrite would require supporting a proprietary processor, add recovery risk, and offer no demonstrated latency benefit. This leaves analog controls and conversion behavior bounded by the existing hardware; bare-metal firmware belongs to IronWave.

Public Linux implementation research is permitted for original Rust host code. A persistent Easy Start setting is a distinct, confirmed setup operation, never a probe side effect. See [P1-01/02](../specs/phase-1-clarifications.md).

**Gate:** [USB-05](../specs/SPEC-002-usb-and-controls.md); confirm stock-driver operation after unbind. A successful codec proof does not establish hardware recovery.
