# ADR-006 — Configurable URB packing and bounded packet pacing

**Accepted; partially superseded by [ADR-010](ADR-010-solo-clock-selection.md)** · [Source history](../architecture.md#sources-and-precedence)

Allow 1, 2 or 4 microframes per URB and change packing only while idle. Larger batches reduce completion overhead at the cost of latency; fixing all URBs at one microframe eliminates that tradeoff. Use a verified ring and bound each packet by its endpoint and frame geometry independently of batching.

The original choice used capture-derived implicit feedback rather than resampling or relying on nominal fixed packet sizes. The observed Solo endpoints advertise synchronous data: **ADR-010 controls clock selection**. Do not introduce a mandatory capture dependency or treat the ideal schedule as the measured schedule.

**Gate:** [USB-02–04](../specs/SPEC-002-usb-and-controls.md), INV-03/04, playback-only and duplex evidence, and a 60-minute physical zero-xrun soak with `nr_packs=2`. If traces contradict the candidate, revisit pacing without dropping packet bounds.
