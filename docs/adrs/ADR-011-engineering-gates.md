# ADR-011 — Make engineering evidence a build input

**Accepted.** Applies to Scarlett-RS and future workspace members. Implements [SPEC-005](../specs/SPEC-005-engineering-gates.md); [ADR-005](ADR-005-verification-tiers.md) still governs formal methods and release obligations.

The existing gate runs proofs and examples, but a passing build alone cannot distinguish test-first development from a test that never exercised the change. A coverage percentage alone cannot establish correctness. Require replayable test evidence linked to a spec and decision, ordinary-test coverage, checked laws, linted documentation, reproducible release artifacts and security checks in one local/CI gate.

We considered a contributor checklist and coverage reports without thresholds. Neither fails when evidence disappears. The chosen gate costs verifier time, requires Git history for replay, and needs access to current vulnerability advisories. Keep product builds independent of that network access.

Policy, proof assumptions, exclusions and thresholds are reviewed source. If a gate is wrong, correct it with a regression case or supersede this decision explicitly. A broken or unavailable tool blocks its check.
