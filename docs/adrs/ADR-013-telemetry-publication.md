# ADR-013 — Publish coherent telemetry outside the IRQ

**Accepted:** 2026-12-02, project owner. Supplements [ADR-004](ADR-004-control-telemetry-abi.md) for [SPEC-001](../specs/SPEC-001-control-telemetry-abi.md). This decision governs what a mapped reader can observe. It does not freeze a field table.

RX and TX update their own counters. A single publisher assembles the 4096-byte page outside IRQ context. A successful read returns one complete publication from one reset epoch. The publisher may sample RX and TX at different instants. If publication races a read, the reader retries or reports no fresh sample. A reset is acknowledged only after the new epoch has been published. Reading or resetting independent atomic fields alone would not give these guarantees.

Before disconnect teardown completes, publish a final `Detached` snapshot. Existing read-only mappings retain it until their last unmap. After disconnect, new mappings and hardware operations fail. A replug gets a new page; it cannot revive a previous attachment's mappings.

Wire fields are little-endian. Once published, offsets are immutable. Minor versions may append fields with a checked size; reject incompatible majors before interpreting the data. Producers zero reserved bytes, readers ignore unknown output bits, and writers reject unknown input flags. An explicit validity bit distinguishes unavailable metrics from measured zero.

**Verification and freeze:** model concurrent RX/TX, reset, read and unplug. Check initialization, layout and old-client fixtures, exercise mapped disconnect in the guest, and measure IRQ cost. Review exact offsets, histogram edges and queue-depth limits separately before freezing them. Keep the mapping unpublished until its implementation and lifetime checks pass; revising a published contract requires compatibility review.
