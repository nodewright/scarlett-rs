# SPEC-003 — Studio workflows, CLI, UI and tuner

**Accepted baseline:** ADR-007/008 as amended by [ADR-014](../adrs/ADR-014-solo-first-delivery.md) and [P1-02/03](phase-1-clarifications.md). [Reference session](../guides/ardour-nam-rig.md) · [Verification obligations](../planning/verification.md).

| APP-01 profile | Rate / quantum / packing | Effective routing and controls |
| --- | --- | --- |
| Live guitar | 48 kHz / qualify 128 then 64 / observe effective packing when available | Ch 2 INST → Ardour → gate, NAM and cab if needed. Hardware Direct Monitor off; Ch 1 isolated; tuner taps dry Ch 2. |
| DI recording | 48 kHz / qualify 128 then 64 / observe effective packing when available | Save Ch 2 before effects with optional processed monitoring; optionally record Ch 1 to an independent mic track. No mic in the amp path. |
| Voice / restore | 48 kHz / 64 / 4 on the candidate | Mic, configurable Air and Direct Monitor on; leave the guitar processing path out. Restore the prior reversible control and graph state on exit. |

Packing is a driver setting, not a PipeWire quantum. On the candidate, only select supported packing/depth pairs while idle and verify the applied pair. On stock, record unavailable controls as unavailable. No profile writes persistent MSD settings. The 48/32 and 96/32 driver benchmarks in VER-05 are separate from these musician profiles.

- **APP-02 — One control interface.** CLI and GPUI expose the same supported operations, profiles and packing. CLI offers JSON telemetry; UI renders only supported device controls and identifies xruns. Compare outcomes for Solo, missing capabilities, unknown future bits and disconnect. Preserve old-client fixtures.
- **APP-03 — Profile switch.** A successful switch means effective hardware and PipeWire settings and routes agree with the profile. For busy streams, device loss or partial graph failure, never claim success; restore reversible state or report the residual configuration. Specify quiescing, retry and concurrent-switch behavior before implementation. Prove the transaction model once defined, inject failures in the real coordinator, then run live playtests.
- **APP-04 — Pitch.** Tap dry Ch 2 without interrupting other apps. YIN/MPM with interpolation, A4=440 Hz configurable and drop presets. Prove numeric bounds/termination; measure ±0.1 cent on steady E1–E6 input, <15 ms tracking/display delay **after lock**, and report cold acquisition separately.
- **APP-05 — Display.** Strobe and jitter display target 60–120 FPS including 120 on a suitable display; <1% CPU on the target Ryzen under streaming load. No telemetry syscall per frame. Measure the actual GUI/graph, including frame times and CPU accounting. Synthetic UI tests cannot establish these metrics.

### Live-guitar switch — APP-03

1. Acquire exclusive switch ownership without waiting. Contention returns busy before any write. Read supported capabilities and effective settings for the same attachment. Reject unsupported required controls or unknown starting values before writing.
2. The first target is 48,000 Hz / 128 frames, Input 2 Inst on, Direct Monitor off, Ch 2 routed to Ardour and Ch 1 absent from the guitar path. A separate mic track is allowed. Report success only when the effective controls and graph match. An already matching session needs no write. Otherwise a recording returns busy before changes; never stop it automatically.
3. Apply only differences. On rejection, missing or mismatched readback, or detach, fail the request. Restore attempted changes in reverse order against the original attachment; check the resulting state independently. Report verified restoration or the prior and final values, explicitly marking anything unknown. Do not retry automatically. A fresh request starts with fresh observations.
4. The simulated entry point exercises the same coordinator on normal and failing backends. Verify readback, absence of writes on rejection/no-op, and compensation using symbolic inputs and CLI regressions. Real PipeWire, ioctl and hotplug behavior require their own integration evidence.
