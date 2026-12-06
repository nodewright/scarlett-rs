# ADR-005 — Match each verification method to a failure mode

**Accepted** · [Source history](../architecture.md#sources-and-precedence)

Lifecycle leaks, bad DMA ranges, ring ordering, arithmetic drift and kernel ownership fail in different ways. Use protocol models with trace replay (Quint; TLA+/TLC and Apalache), Kani on Rust, deductive proofs (Verus, Creusot, Aeneas/Lean), and Miri/Loom on executable paths and interleavings. Retain kernel and physical measurements for environmental claims.

Examples and fuzzing alone cannot establish universal invariants. A single verifier does not cover all these semantics. The cost is maintaining several pinned environments and recording the boundary of each result.

**Gate:** [VER-01–05](../specs/SPEC-004-verification-and-release.md) and the [obligation register](../planning/verification.md). Model evidence cannot close a production proof. Changes to designated laws, assumptions or blocking gates require explicit review.
