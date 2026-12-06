# ADR-009 — Qualify the driver in a passthrough guest before host use

**Accepted** · [Source history](../architecture.md#sources-and-precedence)

Use QEMU/virtme-ng, an instrumented `CONFIG_RUST=y` kernel and exclusive physical Solo USB passthrough for kernel iteration. Mocked USB alone misses device behavior; direct experimental host loads put the daily workstation at risk. Guest jitter makes the guest unsuitable for final physical latency qualification.

**Gate:** [VER-04/05](../specs/SPEC-004-verification-and-release.md). Provide `just test-vm` at guest bring-up, preserve kernel config and serial logs, exercise suspend/unplug/duplex with KASAN and locking/leak checks. Promote only the tested candidate. On failure release the device, restore stock binding and routing, and confirm stock duplex. No blanket blacklist of other USB audio devices.
