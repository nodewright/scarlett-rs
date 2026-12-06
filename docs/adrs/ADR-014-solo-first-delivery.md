# ADR-014 — Qualify the Solo as a guitar and recording interface

**Accepted, 2026-12-06.** Supersedes the second-transport delivery gate of [ADR-001](ADR-001-two-phase-stack.md) and the target applications of [ADR-007](ADR-007-alsa-pipewire.md).

The bench has one Scarlett Solo 3rd Gen. Its stock loopback results vary across starts. A working recording session and a controlled comparison on that unit tell us more about daily usability than a simulated PCIe device or a playtest in a different host.

**Decision.** Deliver the Solo USB/ALSA driver, control ABI, PipeWire profiles, CLI, GUI and tuner. Qualify live guitar, dry DI recording with an optional independent mic track, and voice/restore in Ardour on Nobara. Establish the stock-driver/LV2 reference before substituting the qualified driver; compare the separate Rust plugin later on the same driver. Mímir supplies workstation observations. Neither project is a runtime dependency of the driver. IronWave is an unscheduled hardware idea.

**Consequences and gates.**

- [ABI-02/05](../specs/SPEC-001-control-telemetry-abi.md): keep all v1 wire assignments, reserved space, capability rejection and frozen-client checks. Exercise absent and unknown capabilities without building a second transport.
- [APP-01–05](../specs/SPEC-003-studio-workflows.md): one profile operation coordinates reversible hardware and graph settings. Record dry Ch 2, monitor a processed return, and keep Ch 1 and the tuner independent of the effects chain.
- [VER-04/05](../specs/SPEC-004-verification-and-release.md): keep guest-first promotion, the driver latency limits, loaded soak and stock reclaim. Measure the live rig separately using the [comparison procedure](../guides/ardour-nam-rig.md).

**Alternatives and recovery.** Requiring a custom plugin or board before shipping would delay a usable rig and obscure which component changed its performance. The stock driver and reference session remain the fallback. Replace the qualification target or schedule another transport only by reviewing this decision and its linked criteria.
