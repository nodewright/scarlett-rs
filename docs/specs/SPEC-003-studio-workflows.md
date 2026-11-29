# SPEC-003 — Studio workflows, CLI, UI and tuner

**Accepted baseline:** original SPEC-003; ADR-007/008 and [P1-02/03](phase-1-clarifications.md). [Verification obligations](../planning/verification.md).

| APP-01 profile | Rate / quantum / packing | Effective routing and controls |
| --- | --- | --- |
| Rocksmith 2014 | 48 kHz / 32 / 2 | Ch 2 dry mono → 32-bit PipeASIO + RS_ASIO; Ch 1 remains isolated. Inst on, direct monitor off by default. Report MSD state; profile activation cannot change it persistently. |
| Guitar Rig / DAW | 96 kHz / 32 or 64 / 1 or 2 | Both inputs available, Inst on, Air optional, direct monitor off. |
| Voice / streaming | 48 kHz / 64 / 4 | Mic, configurable Air, direct monitor on. |

- **APP-02 — One control interface.** CLI and GPUI expose the same supported operations, profiles and packing. CLI offers JSON telemetry; UI renders only supported device controls and identifies xruns. Test the same outcomes across Scarlett, simulated IronWave, unsupported controls and disconnect.
- **APP-03 — Profile switch.** A successful switch means effective hardware and PipeWire settings and routes agree with the profile. For busy streams, device loss or partial graph failure, never claim success; restore reversible state or report the residual configuration. Specify quiescing, retry and concurrent-switch behavior before implementation. Prove the transaction model once defined, inject failures in the real coordinator, then run live playtests.
- **APP-04 — Pitch.** Tap dry Ch 2 without interrupting other apps. YIN/MPM with interpolation, A4=440 Hz configurable and drop presets. Prove numeric bounds/termination; measure ±0.1 cent on steady E1–E6 input, <15 ms tracking/display delay **after lock**, and report cold acquisition separately.
- **APP-05 — Display.** Strobe and jitter display target 60–120 FPS including 120 on a suitable display; <1% CPU on the target Ryzen under streaming load. No telemetry syscall per frame. Measure the actual GUI/graph, including frame times and CPU accounting. Synthetic UI tests cannot establish these metrics.
