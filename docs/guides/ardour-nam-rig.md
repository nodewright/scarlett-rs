# Record a dry DI and monitor a NAM guitar rig in Ardour

Use the same session for rehearsal and for the [#80 comparison](https://github.com/nodewright/scarlett-rs/issues/80). A stock run needs no project driver, custom plugin, or background Mímir service. Schedule physical access separately from guest passthrough. Capture the existing graph, device controls and effective clock settings before changing them.

## Reference session

1. Use the stock `snd_usb_audio` driver and a 48 kHz Ardour session on PipeWire. Begin at a 128-frame quantum, then repeat at 64; read back the effective rate and quantum for each run. Record the actual versions of Ardour (9.8 is the initial LV2 target), PipeWire, the NAM LV2 and LSP plugins. Use qpwgraph to inspect connections if needed.
2. Plug the guitar into Ch 2, enable INST, set its physical gain to minimum, and disable Direct Monitor so the dry hardware return does not double the processed return. [Focusrite specifies +12.5 dBu maximum input](https://focusrite.com/products/scarlett-solo-3rd-gen) **in instrument mode at minimum gain**. Record any other gain setting explicitly. The knob is not a software readback; the line-input loopback calibration is a different setup.
3. Record Ch 2 on a mono **dry DI** track before any effects. Send that track to a monitored guitar bus: **LSP Gate → `neural-amp-modeler-lv2` → LSP Impulse Responses → stereo output**. Keep the dry track out of the monitor mix apart from that send. Use a cab IR for an amp-head capture and bypass it for a full-rig capture; if metadata is absent, make and record a manual choice. Give the tuner a dry tap. For a mic take, arm Ch 1 on a separate mono track; excite each input independently and verify isolation on playback.
4. Save the session and a repeatable dry passage. Record the `.nam`/IR source, version or hash, capture type, trims, gate settings, IR bypass, guitar/pickup settings and monitor path. Suitable capture sources include TONE3000, Amalgam Audio, Mirror Profiles and `pelennor2170/NAM_models`; retain the license before sharing a capture. Confirm the capture's expected sample rate. Save/reopen and listen to both the dry take and the monitored return.

## Compare one change at a time

| Run | Keep fixed | Change |
| --- | --- | --- |
| A · playable reference | Same Solo, USB port, session, model, IR, recorded passage, levels and defined background load | Stock driver + LV2 at 48 kHz, first 128 then 64 frames |
| B · driver comparison | Repeat A with the same LV2 binary and settings, including both quanta | Only the exact guest-qualified candidate after [#77](https://github.com/nodewright/scarlett-rs/issues/77) promotion |
| C · plugin comparison (external follow-up) | Fix driver, quantum, capture, IR, host build and passage. Repeat the LV2 control on that host if it changed | Replace LV2 with the Rust VST3 on Ardour 9.11+; verify mono instantiation and session recall |

For each configuration record multiple fresh starts, including interrupted ones, run duration, kernel/driver/host revisions, effective graph and PCM settings, RT scheduling, background load, DSP load/headroom and directional xruns. Use Mímir’s existing OS audit for CPU policy, scheduler/IRQ services and workstation drift; record unavailable observations as unknown. Do not apply a CPU quota to the audio processes as a tuning step.

Measure **dry analog round-trip** with the established [output-to-line-input impulse procedure](../planning/hardware-baseline.md#stock-analog-round-trip-latency--2026-12-02). Separately measure **processed monitoring** with the chain active: record a repeatable input/reference and the physical monitor return on a common timebase, documenting endpoints, gain, detection method and uncertainty. Use an audible transient that opens the gate; a missed detection is not zero latency. Report distributions and outliers per start; do not convert interrupted streams into clean times or infer latency from quantum alone. Record dry peak level, clipping, channel isolation and audible discontinuities. A win is lower repeated physical latency at equal stability, or a smaller stable quantum under equivalent load. Report ties and regressions too.

Exercise voice/restore, busy streams, unplug and failed graph changes. Read back routes and reversible controls. Restore the original graph and stock duplex after the trial. A session playthrough is separate from the [30-minute guest and 60-minute loaded release gates](../specs/SPEC-004-verification-and-release.md).

## Handoff to the separate Rust plugin

| Plugin milestone | What to bring back to the rig |
| --- | --- |
| 1 · mono VST3 | Load a known `.nam` off the audio thread, run inference and a sample-rate-derived 5–10 Hz post-model DC blocker. Check output against a reference render. Test mono tracks in Ardour 9.11+; use independent model state per channel for stereo and test reset. |
| 2 · loader and GUI | File picker, model metadata, meters and session recall. Worker constructs models; separate bounded worker→audio and audio→worker queues transfer and retire them. If retirement is full, keep playing the current model. Exercise repeated loads, bad files, reset and shutdown; no allocations, frees, locks or syscalls in `process()`. |
| 3 · calibration and A2 | Input trim in dB = interface maximum dBu − capture input reference dBu. Offer manual trim when metadata is missing, optional metadata-based normalization targeting −18 dB, output trim and an A2 width control when supported. Handle rate mismatches explicitly before monitoring. Test licensed A1/A2 examples and state recall. |
| 4 · optional cab | Compare integrated IR against the external loader. Respect full-rig metadata and manual override. Measure and report added latency, including any resampling. |
| 5 · optimization and packaging | Benchmark worst observed callback time and xruns at 64 frames on the target Ryzen. Compare native/LTO and portable builds; qualify runtime CPU dispatch for distributed plugin binaries. CLAP and standalone are follow-ups. |

Candidate components for the plugin project are `nih-plug` or a maintained fork, `nam-rs`, `rtrb`, `egui`, and optionally `realfft`/`rubato`. Pin and check the exact versions, supported architectures, licensing, native dependencies and real-time behavior in **that** project. Scarlett release acceptance uses the playable LV2 reference and does not wait for these milestones.
