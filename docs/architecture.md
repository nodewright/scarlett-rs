# Solo audio stack

The target is the **Focusrite Scarlett Solo 3rd Gen (`1235:8211`)** on the MSI MS-7C35/X570, Ryzen 9 3950X (16 cores / 32 threads), running Nobara Linux. Keep the Solo firmware and physical gain controls. The [bench inventory](planning/hardware-baseline.md) identifies the observed high-speed root-hub port; it does not establish whether the port is wired directly to the CPU.

## From the jack to the headphones

| Layer | Responsibility |
| --- | --- |
| Solo | Ch 1 is the XLR mic (RØDE); Ch 2 is the line/instrument jack (guitar in INST). Playback is a stereo L/R pair. Confirm input isolation physically. |
| `crates/audio-core`, `crates/audio-proto` | Allocation-free transport calculations, packet admission, ring ownership, capability checks and versioned control/telemetry wire formats. The [stock clock evidence](adrs/ADR-010-solo-clock-selection.md) governs playback pacing. |
| `driver/snd-scarlett-rs` | Claim only the Solo, expose ALSA PCM to PipeWire, handle USB transfers, power and teardown. Keep raw kernel bindings in the audited FFI boundary. `/dev/scarlett0` carries discrete controls and read-only mapped telemetry, not application audio. |
| Solo userspace (planned `app/scarlettctl`, `app/scarlett-ui`, `crates/tuner-dsp`) | CLI and GPUI share verified controls and effective profile readback. The tuner takes a parallel dry Ch 2 tap. Users can run the CLI without a display. |
| PipeWire and Ardour | Route the physical inputs independently, record the DI before effects, monitor the processed guitar, and save the session. The [rig guide](guides/ardour-nam-rig.md) defines the reference chain. |
| Companion projects | Mímir audits the private workstation profile, CPU policy, scheduler, cooling and drift. The separate Rust NAM plugin owns amp inference, calibration, UI and optional cab processing. Neither belongs in a USB callback or changes the live graph behind `scarlettctl`. |

`specs/quint` and `proofs/` hold models and proof targets; `test/virtme` owns guest qualification. The [verification register](planning/verification.md) distinguishes checked host code and guest evidence from physical results. The table describes target responsibilities, not a claim that the complete driver has passed host qualification.

## Possible future hardware

IronWave was a proposal for a separate ARM64 PCIe-over-OCuLink interface with its own analog front end, variable-impedance guitar input and re-amp output. There is no board, firmware, simulator or latency target on the Solo release roadmap. Existing ABI assignments remain stable.

## Sources and precedence

The baseline of 2026-11-29 comprised **01 System Architecture**, **02 Technical & Formal Verification SPECs**, and **03 Architecture Decision Records**. Their active content is maintained here, in [SPEC-001–005 and ADR-001–014](../README.md#decision-and-specification-index), and in the [roadmap](planning/roadmap.md). The [pre-migration revision](https://github.com/nodewright/scarlett-rs/tree/4a7cd6645962c63a361ef4472f3f13d7754a0268) retains the original imports. Later accepted decisions take precedence, notably for clock selection, persistent Easy Start writes, telemetry publication and Solo release scope.
