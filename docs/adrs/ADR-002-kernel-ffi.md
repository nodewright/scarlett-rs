# ADR-002 — Out-of-tree Rust kernel module with an audited FFI boundary

**Accepted** · [Source history](../architecture.md#sources-and-precedence)

The design needs USB isochronous scheduling and native ALSA PCM without a second audio bridge. Implement `snd-scarlett-rs` for a pinned Rust-enabled Linux 7.x kernel. Keep raw USB, ALSA and miscdevice bindings in `driver/snd-scarlett-rs/src/ffi/`, behind safe interfaces with explicit ownership, cancellation and mapping lifetimes. Forbid owned unsafe code elsewhere.

Userspace USB would add a scheduling/bridge boundary; a custom PipeWire plugin would lose direct ALSA compatibility. The module instead incurs a kernel-version maintenance burden and a small trusted base. If an abstraction needs unsafe outside the boundary, review the design before introducing it.

**Gate:** [USB-04](../specs/SPEC-002-usb-and-controls.md) and [VER-04/05](../specs/SPEC-004-verification-and-release.md): under 500 SLOC in the shim, safety contracts, mock Miri runs and instrumented guest stress. Rebind the stock driver on failed qualification.
