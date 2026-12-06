# ADR-004 — Versioned control ABI and a read-only telemetry page

**Accepted** · [Source history](../architecture.md#sources-and-precedence)

Frequent UI updates should not require text parsing, syscalls per frame, or blocking the IRQ writer. Share an allocation-free `no_std` wire definition; use ioctl for discrete operations and a 4096-byte read-only mapping for telemetry. Check compatibility before interpreting the page.

Polling sysfs/debugfs adds overhead; ALSA controls alone do not represent the structured histogram and transport-independent capabilities. The mapping makes layout, initialization, snapshot consistency, reset and lifetime compatibility obligations.

**Gate:** [ABI-01–05](../specs/SPEC-001-control-telemetry-abi.md): prove byte initialization/layout, test incompatible clients, model concurrent access and measure the actual writer. Do not freeze field offsets until the snapshot and disconnect contracts are specified.
