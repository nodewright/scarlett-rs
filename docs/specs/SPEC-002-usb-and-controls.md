# SPEC-002 — Solo USB transport and controls

**Accepted baseline:** original SPEC-002 as amended by [ADR-010](../adrs/ADR-010-solo-clock-selection.md) and [P1-01/02/04](phase-1-clarifications.md). [Bench facts](../planning/hardware-baseline.md) · [evidence register](../planning/verification.md).

| ID | Input and required result | Verification |
| --- | --- | --- |
| USB-01 | Match `1235:8211` at high speed. Stereo `S32_LE`, 24 significant bits, 44.1/48/88.2/96/176.4/192 kHz. Capture Ch 1 mic, Ch 2 guitar; playback L/R. Validate descriptors/altsettings before publishing a device. | Parser bounds and characterization fixtures; guest enumeration and physical channel-isolation test. |
| USB-02 | Before processing each isochronous packet check endpoint size, frame alignment, offset and DMA capacity; also check available ring space before copying. A bad packet is dropped/counted without corrupting adjacent packets. | INV-02 Kani plus malformed-packet and ring integration tests. See kickoff scope below. |
| USB-03 | 125 µs service interval; group 1/2/4 microframes per URB, ultra-low-latency target 4–6 URBs in flight. Packet sizes respect nominal rate bounds and endpoint limits. Verify the actual playback-only and duplex schedule on the stock driver before committing the clock algorithm. | INV-04 production proof and stock trace replay, including a fractional rate. An ideal schedule model is separate evidence. |
| USB-04 | Register ALSA PCM; quiesce URBs before releasing buffers or suspending; balance PM references, restore control state and tolerate failed probe, xrun recovery and unplug. Enforce FIFO ownership across wrap; support independent playback, capture and duplex. | INV-01/03, model conformance, KASAN/lockdep/leak stress, 30-minute guest milestone and 60-minute release soak. |
| USB-05 | Initialize via the vendor interface/EP0, query firmware and establish supported operations. Air, Inst/Line and Direct Monitor require validated commands/readback. Probe and profiles do not persistently disable Easy Start. Report unknown status accurately. | Known-answer codec tests, round-trip/range proofs, model side effects including cancelled/unsupported setup, then guest checks on reversible controls. |

### Kickoff slice of USB-01/02

1. At an **already identified standard endpoint descriptor boundary**, recognize the seven-byte prefix for observed alt 1: length 7, type 5, address `0x01` or `0x81`, attributes `0x0d`, little-endian maximum 200, interval 1. Return the direction; ignore bytes after this descriptor. Reject truncated or mismatched prefixes. This is a Solo fixture contract, not a configuration-tree parser or general UAC2 claim.
2. Given byte offset, actual `u32` length, frame stride, endpoint maximum and DMA capacity, return exactly the half-open byte range iff stride is nonzero, length is frame-aligned, fits the endpoint and the mathematical end fits the DMA buffer. An empty packet at the buffer end is valid; offset past the end is not. No wrapping or panic. Caller must supply the actual buffer capacity; ring availability and memory lifetime stay separate.

### USB-01 — Solo AudioStreaming formats

`validate_solo_streaming_endpoints` checks one complete configuration. Within **each** selected interface (1 or 2, alt 1), require the matching endpoint and exactly one of each UAC2 class-specific interface descriptor below, at descriptor boundaries:

- `AS_GENERAL` (16 bytes): Type I, `bmFormats` = PCM alone (`0x00000001`, little-endian), two channels.
- `FORMAT_TYPE` for Type I (6 bytes): four bytes per subslot, 24 significant bits.

Do not borrow declarations from another interface or altsetting. Missing, duplicate or incompatible declarations are `UnsupportedStreams`; invalid framing or a wrong fixed descriptor length is `Malformed`. Other well-framed descriptor subtypes remain opaque. This checks the stock wire format, not terminal routing, clock sources, supported sample rates or physical channel assignments.

### USB-04 — Host lifecycle and explicit restart

The `audio-core` state machine consumes serialized notifications for **one device attachment**. Count a successful submission until its completion or acknowledged cancellation. The stream owner accounts for its held runtime-power reference; requesting cancellation or observing unplug does not release a resource. A future driver must serialize notifications, match each completion to its request, and keep the owner alive through teardown.

1. Successful probe reaches `Idle`; explicit prepare (power acquired) and start are required for `Running`. A failed probe unwinds to `Detached`. Only `Running` admits submissions; counter overflow and invalid events are rejected without changing state.
2. Stop, xrun, suspend and unplug close admission immediately. Drain completions before releasing stream power. Publish `Idle` or `Detached` only when both counts are zero (INV-01). Unplug overrides any pending destination; late start, resume or recovery must not revive the attachment.
3. After suspend, restore controls before reporting `Idle`. Xrun recovery also finishes in `Idle`. Neither path restarts audio; ALSA must explicitly prepare and start. An unsuccessful restore leaves a quiescent fault. Internal drain stages are not new wire ABI values.

Check the production transition function, replay at least 10,000 Quint traces, and check the bounded model for quiescence and recovery under eventual completion and power release. These host obligations do not demonstrate USB cancellation, PM callbacks or control restoration on hardware.
