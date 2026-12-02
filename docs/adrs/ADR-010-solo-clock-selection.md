# ADR-010: Select Solo playback pacing from device evidence

**Accepted:** 2026-11-29, project owner. **Scope:** Scarlett Solo 3rd Gen, `1235:8211`. Partially supersedes ADR-006 and the implicit-feedback assumption in SPEC-002 §2.2. The [stock trace and host calculator](../planning/verification.md#synchronous-playback-calculator--usb-03-inv-04) support bus-synchronous playback. Guest validation remains open.

## Context

ADR-006 assumes an asynchronous device clock and makes capture frame counts the source of playback packet sizes. On the [attached Solo](../planning/hardware-baseline.md), both streaming endpoints advertise synchronous USB data (`bmAttributes = 0x0d`); the stock ALSA stream report agrees. Its vendor interrupt IN endpoint is not an audio feedback endpoint. Descriptors identify the candidate mode, but do not establish the stock driver's scheduling behavior or rule out device quirks.

## Decision

Investigate bus-synchronous playback first. Before selecting the shipping algorithm, capture **stock-driver** packet lengths and timing for playback alone and for duplex. Check which endpoints are actually active, including whether the driver starts capture internally for a playback-only client. Include 48 and 96 kHz and at least one fractional-frames-per-microframe rate (44.1 kHz). Compare accumulated frame counts as well as per-packet sizes. Record the device revision, altsettings, rate, duration and trace interpretation.

Keep configurable `nr_packs ∈ {1, 2, 4}`, idle-only retuning, descriptor validation and the INV-04 packet bound. Packing changes how many microframes a URB carries; it does not change the endpoint's per-packet maximum. Telemetry must distinguish measured values from unavailable feedback; do not invent capture-derived values when capture is inactive.

## Alternatives and consequences

- **Always pace playback from capture:** matches the original design, but introduces a capture dependency that the descriptors do not establish.
- **Implement synchronous scheduling immediately:** simpler, but could bake an undocumented device or stock-driver behavior into the ABI. The trace and standalone playback test are the cost of avoiding that mistake.

**Exit and rollback:** use the observations to justify one pacing mode, replay representative sequences against the production packet calculator, and validate standalone playback and duplex in the guest. If traces contradict bus-synchronous scheduling, stop the pacing work and revisit this ADR with the evidence. Keep the device usable on `snd_usb_audio`; the decision does not require a firmware change or prescribe an IronWave clock.
