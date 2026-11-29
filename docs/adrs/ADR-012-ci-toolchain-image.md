# ADR-012 — Prebuild the private CI toolchain

**Accepted; qualification pending.** Implements ENG-08–11 in [SPEC-005](../specs/SPEC-005-engineering-gates.md). Setup time is paid on every fresh runner. A private `linux/amd64` GHCR package linked to this repository amortizes installation and permits local replay of the same environment. Caching individual installation directories would couple verification to mutable paths and partial installs.

Key the tool environment by its provisioning inputs. Resolve an image by key, execute by digest, and check the binaries against the candidate checkout. Build once on an absent or invalid image; authentication and service errors are not cache misses. Only a trusted default-branch publisher may write the package. Validate topic-branch images locally on their runner. Images contain no product source, credentials, or verification results.

Use pinned stable releases and stable build features. Kani's released verifier requires its own exact nightly compiler; only proof execution may use it. Use a linted, digest-pinned recipe and verify downloaded binaries. Keep the native gate available for rollback. Enable image-first verification only after measuring hosted parity and setup time.
