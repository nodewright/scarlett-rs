# ADR-001 — Build Scarlett first; keep the host stack transport-independent

**Historical delivery scope; superseded by [ADR-014](ADR-014-solo-first-delivery.md).** The capability and wire compatibility requirements remain. [Source history](../architecture.md#sources-and-precedence).

The Solo is available for daily use and bench testing. Starting with the RK3588 board would make host development depend on PCB fabrication, analog validation and firmware bring-up. A Scarlett-only application would instead incur a second implementation.

Build the USB driver first. Share `audio-proto`, capability negotiation, the real-time core, CLI and GUI across USB and future IronWave PCIe. Keep URB parameters out of common control logic except as optional transport-specific data. IronWave hardware and its latency targets are outside Scarlett delivery.

**Gate:** [ABI-02 and ABI-05](../specs/SPEC-001-control-telemetry-abi.md) and [APP-02](../specs/SPEC-003-studio-workflows.md). Run the same client against Scarlett and a second transport fixture; preserve the old client’s view when adding capabilities.
