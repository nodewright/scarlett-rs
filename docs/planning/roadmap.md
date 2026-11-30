# Delivery roadmap

**Deliverable:** a daily-usable Phase 1 stack for the existing Solo; M5 demonstrates an extensibility boundary. Designing the IronWave PCB, analog front end, PCIe transport and firmware is a later project. Keep the [imported workspace layout](../../README.md#original-plans); create each directory when it has a buildable or checkable artifact.

## Phases and first handoffs

The numbered delivery phases below are work packages inside the Scarlett-first architecture. Only the last prepares the IronWave interface; it does not start the board build.

| Delivery phase | Depends on | Start with | Exit / blocker |
| --- | --- | --- | --- |
| 0. Contracts and arithmetic | Accepted baseline and bench descriptor limits | Split records; model `floor(n × rate / 8000)` over natural numbers. | Check the cumulative error and packet bounds in Lean. No clock selection without stock traces. |
| 1. First production proof (part of M1) | USB-01/02 and the observed altsetting | Pin the workspace and implement the endpoint prefix and byte-range validator. | Regression tests and Kani pass on production functions. Configuration walking, ring availability and DMA lifetime remain open. |
| 2. Complete M1 | Phases 0–1; bench trace before finalizing pacing | Extend from the prefix to full configuration/altsetting validation; establish the model-to-Rust lifecycle replay. Work through ABI, ring, codec and pacing proofs in the register. | M1 gates below, including concurrency; unresolved ABI or ownership choices block their components. |
| 3. Guest controls (M2) | M1 and a pinned instrumented guest | Establish probe/unwind and a read-only `GET_INFO` round trip before a reversible write. | Prove dispatch, validate guest teardown and reclaim the Solo with the stock driver. |
| 4. Streaming (M3) | M2 and ADR-010 trace review | Playback alone and capture alone before first duplex run. | Guest and physical qualification tracked separately; no host trial before the guest gate. |
| 5. Music workflows (M4) | M2 control ABI, M3 for real audio | Deliver one CLI profile round trip, then add failure recovery, the other profiles and the GPUI/tuner. | All APP-01–05 evidence, including live input isolation and post-lock latency. |
| 6. IronWave readiness (M5) | Stable Phase 1 ABI/client | Replay an old client against a synthetic transport with a different capability map. | ABI-05 and M5 fixture checks; PCIe implementation/latency remain unverified. |

## First work item and its successor

**Completed kickoff:** `crates/audio-core` recognizes endpoint prefixes for the [observed Solo](hardware-baseline.md) and validates packet byte ranges. Regression cases include truncation, zero stride, endpoint overflow, partial frames, empty packets, exact ends and overflowing offsets. The [verification register](verification.md) records the Kani domain and bounds, and the separate Lean model result. Drop accounting and continued processing of unrelated packets belong to driver integration.

In parallel, the stock-driver bench session can settle the clock question; it needs no new driver. Record the trace and stock loopback baseline **before** switching device ownership.

**Configuration walking:** `validate_solo_streaming_endpoints` checks the whole configuration’s framing and requires the matching endpoint and stereo PCM format in each selected altsetting. The [USB-01 format checks](../specs/SPEC-002-usb-and-controls.md#usb-01--solo-audiostreaming-formats) use the 271-byte stock fixture and mismatched declarations for both directions.

**Lifecycle:** the [host-side INV-01 model and Rust replay](verification.md#host-lifecycle--usb-04-inv-01) cover probe, streaming, drain, resume, recovery and unplug with explicit restart. The driver must connect those events to real URB, control and power callbacks in the guest. **Next host-side decision:** settle the ABI wire layout and coherent telemetry snapshot/lifetime contract at the M1 ABI checkpoint below. The independent bench item remains the stock-driver clock trace.

## Milestones and dependencies

| Milestone | Work in dependency order | Evidence to exit |
| --- | --- | --- |
| **M1 — Verified host-side core** (SPEC-001/002/004; ADR-001/004/005/006/010) | Pin Rust and verifier environments. Build `audio-proto` and `audio-core`: wire layout and error handling, packet validation, lifecycle/capability transitions, vendor codec, SPSC ownership and bounded pacing. Connect models to production transitions. Establish local gates used by CI and the instrumented guest build. | ABI layout/old-client fixtures; applicable checks for INV-01–06 and required PR/nightly gates green on actual targets. Packet bounds can proceed while the stock pacing trace is pending; do not declare a clock mode verified from descriptors. No empty harness counts as a passing gate. |
| **M2 — Guest controls and telemetry** (M1; SPEC-001/002; ADR-002/003/004/009) | In `driver/snd-scarlett-rs`, bind only the intended Solo interfaces. Bring up probe/unwind, read-only info, then validated controls and the 4096-byte read-only telemetry mapping; consume them via `app/scarlettctl`. Exercise live mapping across disconnect and teardown. Keep raw bindings in `src/ffi/`. | Guest identifies `1235:8211`, reports supported controls and telemetry, rejects unsupported/invalid commands, and survives disconnect. Read back ordinary changes against hardware; follow [P1-02](../specs/phase-1-clarifications.md) for MSD. Record gaps against the original M2 controls list; do not silently count a missing operation as shipped. Stock driver can reclaim the device. |
| **M3 — ALSA duplex** (M2 + clock evidence; SPEC-002/004; ADR-006/007/009/010) | Implement altsetting/rate selection, URB lifetime, validated per-packet transfer, ALSA PCM mmap and xrun recovery. Test capture, playback alone, then duplex. Validate shared-buffer ownership across wrap, stop, rate change and unplug; a userspace mmap alone does not demonstrate zero-copy across USB DMA. | Guest covers the six rates and `nr_packs` 1/2/4, rejects tuning while running, and passes the architecture’s 30-minute zero-xrun milestone at 48/32 and 96/32. Apply the separate stress, 60-minute and physical latency gates in the [verification plan](verification.md) before release. |
| **M4 — Usable musician workflows** (M2 for controls, M3 for live audio; SPEC-003; ADR-007/008) | Ship profiles through the CLI first, then bind the same operations to GPUI. Rocksmith: dry Ch 2 only to 32-bit PipeASIO + RS_ASIO at 48/32; keep Ch 1 separate. Guitar Rig/DAW: both inputs at 96/32 or 64. Voice: 48/64 with direct monitoring. Add Ch 2 tuner, capability-driven UI and telemetry dashboard. | Verify effective rate, quantum, routing and controls after each switch; exercise a busy stream, device removal and a failed graph update. Restore reversible state or report exactly what remains applied. CLI JSON and UI agree. Demonstrate Rocksmith note detection, simultaneous mic/guitar in Guitar Rig, uninterrupted tuner tap, and measured tuning/rendering gates. |
| **M5 — IronWave compatibility** (stable Phase 1 ABI and tools; SPEC-001/003; ADR-001/004/008) | Exercise a synthetic second transport with a different channel map, no USB packing control, and the reserved IronWave capability bits. Check that preamp/variable-Z/re-amp/DSP controls are selected by capability, not by a Scarlett product ID. | Earlier Phase 1 ABI fixture/client still works; Phase 1 UI hides unsupported controls and the same application can present the simulated IronWave controls. No claim of PCIe, analog, or firmware performance follows from this test. |

## Design checkpoints before the relevant implementation

- **ABI freeze (M1):** settle byte offsets, endianness, reserved bytes, major/minor compatibility, unknown flags and how USB-only metrics are represented on PCIe. Decide what a coherent snapshot means with RX, TX and reset writers; individual atomic fields do not guarantee a consistent multi-field reset. Specify page lifetime for open mappings after unplug.
- **Safe/unsafe boundary (M1/M2):** show how a safe, allocation-free generic SPSC and mmap reader satisfy ADR-002’s unsafe-code quarantine. Check for a suitable audited primitive and account for its trust boundary. If this cannot be done under the accepted rule, bring evidence for an ADR review before introducing an exception.
- **Kernel build (M1/M2):** pin a kernel commit/config, matching Rust/LLVM/bindings and guest tooling. Confirm USB/ALSA symbols are available to an out-of-tree module and which sanitizers run together. Provide the reproducible `just test-vm` entry from ADR-009 when wiring the local/CI gate; orchestration behind it can use Task.
- **Profile semantics (M4):** SPEC-001 rejects live retuning with `EBUSY`, while SPEC-003 promises one-click changes across two systems. Define the stream-quiesce policy, concurrency handling, readback and recovery before exposing the switch. The persistent MSD operation is outside this transaction.

## Promotion and recovery

Start with host-side tests, then guest builds, then QEMU/virtme-ng with exclusive Solo passthrough and debug instrumentation. Promote only the exact guest-tested candidate to an explicitly scheduled host trial. Target only this device; other USB audio devices must remain on `snd_usb_audio`. On failed probe, warnings, xruns or lost mappings, stop the candidate, release the Solo, restore stock binding and graph settings, and confirm stock duplex before concluding rollback. Keep traces tied to the candidate commit, kernel config and physical port.
