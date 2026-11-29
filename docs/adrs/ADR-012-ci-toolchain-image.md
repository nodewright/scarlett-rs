# ADR-012 — Prebuild the private CI toolchain

**Accepted, amended after PR #2.** Implements ENG-08–11 in [SPEC-005](../specs/SPEC-005-engineering-gates.md). A private `linux/amd64` GHCR package linked to this repository amortizes installation and permits local replay of the same environment. Caching individual installation directories would couple verification to mutable paths and partial installs.

Key the tool environment by its provisioning inputs. Only the trusted default-branch publisher may build and push a missing or invalid image. Every hosted verification job consumes a published digest and checks the binaries against its checkout. An unavailable or mismatched image fails verification without an install fallback. Images contain no product source, credentials, or verification results.

Use pinned stable releases and stable build features. Kani's released verifier requires its own exact nightly compiler; only proof execution may use it. Use a linted, digest-pinned recipe and verify downloaded binaries. Native verification remains available locally. Revert the provisioning pins to a known-good published image for CI rollback.
