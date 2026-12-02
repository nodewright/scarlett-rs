# Scarlett-RS

Phase 1 is a Rust audio stack for the Focusrite Scarlett Solo 3rd Gen: a Linux USB/ALSA driver, `scarlettctl`, and a native GPUI control surface with a guitar tuner. Phase 2 is IronWave, a custom PCIe audio interface. The shared control ABI, capability-driven tools, and audio core are the bridge between them.

**Status:** Phase 1 kickoff. The Solo has been identified using the stock driver. See the [obligation register](docs/planning/verification.md) for exact proof coverage. The kernel driver and physical latency qualification are pending.

## Start here

1. [Delivery roadmap](docs/planning/roadmap.md) — first work item, milestone dependencies, and what finishes each milestone.
2. [Hardware baseline](docs/planning/hardware-baseline.md) — what this Solo actually reports, how to reproduce the observations, and which measurements are still needed.
3. [Verification plan](docs/planning/verification.md) — SPEC-004 obligations, evidence boundaries, and bench release criteria.
4. [ADR-010: Solo clock selection](docs/adrs/ADR-010-solo-clock-selection.md) and [Phase 1 clarifications](docs/specs/phase-1-clarifications.md) — decisions from the review. In particular, do not build playback around mandatory capture feedback.

## Build and verify

On x86-64 Linux, use Rustup for `rust-toolchain.toml`, Elan for `lean-toolchain`, the Go version in `tools/quality/go.mod`, and Task 3.54.0. Additional tool pins are in `tools/quality/versions.env`. From the repository root:

```sh
elan toolchain install "$(cat lean-toolchain)"
task install-tools
task install-kani
task verify
```

`task verify` is the CI entry point. It audits the product and model-test lockfiles against fresh RustSec advisories, checks workflow security, lints Rust/Go/workflows, builds rustdoc, checks Markdown links/fragments, runs ordinary tests, enforces **≥95% production Rust line coverage**, replays change evidence, compares release artifacts and runs Kani and Lean. `task lifecycle` also checks the lifecycle model with TLC and Apalache, replays 10,000 Quint traces against Rust, and checks the extracted Rust transitions in Lean. The coverage report is `target/quality/coverage.json`; the [registered Kani harnesses](tools/quality/required-kani.txt) are mandatory. No USB access is needed.

`task build` produces the release library using the pinned compiler, canonical source path, disabled incremental compilation and frozen dependency resolution. For a fresh machine, first run `cargo fetch --locked`. Verification compares SHA-256 for each distributable workspace artifact from two fresh output directories and different checkout paths. This checks the pinned Linux target/toolchain; it does not claim identical binaries across different system linkers or host environments. Advisory data is refreshed separately from the product build.

See [AGENTS.md](AGENTS.md) and the [change evidence example](docs/changes/engineering-gates.json) before changing behavior. CI compares the actual PR merge base or previous push to the candidate. Locally, the default compares uncommitted work to `HEAD`, or a clean `HEAD` to its parent. For a multi-commit change use `QUALITY_BASE=<full-merge-base-sha> task verify`. In a hosted repository require the `verify` job and review on the protected branch; the workflow alone cannot set server-side merge permissions.

### CI toolchain image

The private package `ghcr.io/epicblackwolfz/scarlett-rs-ci` is provisioned from [the Dockerfile](ci/toolchain/Dockerfile), [installer](ci/toolchain/install.sh), [extraction toolchain recipe](ci/toolchain/install-extractor.sh) and version manifests. Only these inputs are sent to the builder. The recipe uses a digest-pinned Linux/amd64 base and checksum-verified release binaries. `task lint-container` runs pinned Hadolint and checks the base digest. `task verify` includes this check locally and in CI (native prerequisites also include ShellCheck). Product builds use exact stable Rust. Kani and Charon use their own pinned compilers only for verification; Aeneas's matching Lean libraries are isolated from the project's Lean toolchain. `task install-model-tools` provisions these dependencies on a native development machine.

From a clean checkout with Git history, Go and Docker, run the same check without installing the native verification tools:

```sh
image=$(go -C tools/quality run ./cmd/ci-image local)
go -C tools/quality run ./cmd/ci-image verify "$image"
```

`local` builds and checks an unpublished image. For a private registry hit, authenticate Docker to the package and use `select` instead. `key` prints the fingerprint without contacting the registry. For rootless Podman, export `CONTAINER_ENGINE=podman`. The process runs as the invoking non-root UID; only the checkout is mounted. Supply `QUALITY_BASE` as for native verification. Product outputs under `target/` are writable; use a clean checkout when comparing environments.

**CI:** the trusted `main` publisher pushes a validated toolchain to private GHCR. All hosted verification jobs pull a published digest and run `task verify` inside it. There is no native installation or local-build fallback. Only the publisher receives package-write permission. Keep the package private and linked to this repository; workflows use the built-in token.

To update a tool, change its manifest and installer checksum (or base digest) and qualify the new recipe locally. A branch referring to an unpublished fingerprint fails explicitly. On trusted `main`, only the publisher builds a replacement. Revert to known-good provisioning pins to roll back. Product tests and advisories are evaluated on every run.

`task install-creusot` provisions the [Creusot 0.16.0 release](https://github.com/creusot-rs/creusot/tree/bd2a1c60706e73bbf0ab720f2399467d5d22ec8c) for codec proofs. Native Linux builds need a C build toolchain, autoconf, GMP and zlib development files, and bubblewrap for opam. Install `rsync`, `unzip` and `bzip2` for the local registry and source archives. The [recipe](ci/toolchain/install-creusot.sh) pins the Rust verification compiler, the opam registry snapshot, upstream Why3/Why3find revisions, and solver downloads. It builds a private switch; the selected tools live under `target/quality-tools/bin/models/creusot`. Product compilation continues to use `rust-toolchain.toml`.

Creusot releases the verifier and `creusot-std` from one [shared workspace version](https://github.com/creusot-rs/creusot/blob/bd2a1c60706e73bbf0ab720f2399467d5d22ec8c/Cargo.toml#L21-L35). Renovate groups the verifier tag in `tools/quality/versions.env` with the Cargo dependency in `proofs/creusot/`. On each update, review the tagged source and refresh its archive SHA-256, the dated Rust compiler and any changed solver pins. `task codec` rejects mismatched versions and regenerates the production obligations.

`task install-verus` installs the checksum-pinned [Verus x86-64 Linux release](https://github.com/verus-lang/verus/releases/tag/release%2F0.2026.11.29.f823b28), its Z3 solver and a private minimal Rust 1.100.0 toolchain under `target/quality-tools/bin/models/verus`. `task versions` runs an executable postcondition in scratch space using `--no-cheating`. This checks that the verifier works; the [ring proof](docs/planning/verification.md#ring-capacity-and-wrap--inv-03) still needs a production ring implementation.

`task install-miri` provisions the pinned nightly's Miri and Rust sources and builds its interpreter sysroot under the quality tools directory. `task miri`, part of `task verify`, uses that sysroot to run the [mock transport checks](docs/planning/verification.md#miri-on-mock-transport-exchanges--ver-02) with strict provenance and Tree Borrows. Neither verification nor a pull-request job installs the sysroot. Product builds stay on pinned stable Rust.

## Decision and specification index

| Decision | Affected specification |
| --- | --- |
| [ADR-001: Two-phase stack](docs/adrs/ADR-001-two-phase-stack.md) | [SPEC-001: Control ABI and telemetry](docs/specs/SPEC-001-control-telemetry-abi.md) |
| [ADR-002: Kernel FFI](docs/adrs/ADR-002-kernel-ffi.md), [ADR-003: Stock firmware](docs/adrs/ADR-003-stock-firmware.md) | [SPEC-002: Solo USB and controls](docs/specs/SPEC-002-usb-and-controls.md) |
| [ADR-004: Control and telemetry ABI](docs/adrs/ADR-004-control-telemetry-abi.md) | SPEC-001 |
| [ADR-005: Verification tiers](docs/adrs/ADR-005-verification-tiers.md) | [SPEC-004: Verification and release](docs/specs/SPEC-004-verification-and-release.md) |
| [ADR-006: USB packing and pacing](docs/adrs/ADR-006-usb-packing-and-pacing.md), amended by [ADR-010: Clock selection](docs/adrs/ADR-010-solo-clock-selection.md) | SPEC-002 |
| [ADR-007: ALSA and PipeWire](docs/adrs/ADR-007-alsa-pipewire.md), [ADR-008: Desktop and CLI](docs/adrs/ADR-008-desktop-and-cli.md) | [SPEC-003: Studio workflows](docs/specs/SPEC-003-studio-workflows.md) |
| [ADR-009: Guest-first qualification](docs/adrs/ADR-009-guest-first.md) | SPEC-004 |
| [ADR-011: Engineering gates](docs/adrs/ADR-011-engineering-gates.md) | [SPEC-005: Engineering acceptance](docs/specs/SPEC-005-engineering-gates.md) · [Contributor instructions](AGENTS.md) |
| [ADR-012: Private CI toolchain](docs/adrs/ADR-012-ci-toolchain-image.md) | SPEC-005 ENG-08–11 |
| [ADR-013: Telemetry publication](docs/adrs/ADR-013-telemetry-publication.md) | SPEC-001 ABI-01/04/05 |

## Original plans

| Baseline v1.0 document | Use it for |
| --- | --- |
| [01 — System Architecture](Scarlett-RS%20%26%20IronWave%20-%20Architecture%2C%20SPECs%20%26%20ADRs/01%20-%20System%20Architecture_%20Scarlett-RS%20%26%20IronWave.docx) | Layers, target workstation, workspace layout, M1–M5 |
| [02 — Technical & Formal Verification SPECs](Scarlett-RS%20%26%20IronWave%20-%20Architecture%2C%20SPECs%20%26%20ADRs/02%20-%20Technical%20%26%20Formal%20Verification%20SPECs.docx) | SPEC-001 ABI, SPEC-002 USB/control, SPEC-003 applications, SPEC-004 verification and release metrics |
| [03 — Architecture Decision Records](Scarlett-RS%20%26%20IronWave%20-%20Architecture%2C%20SPECs%20%26%20ADRs/03%20-%20Architecture%20Decision%20Records%20%28ADRs%29.docx) | Accepted ADR-001–009, including stock firmware, kernel isolation, and transport reuse |

The originals are preserved as imported. Read them together with the linked amendments; the roadmap orders the work and the verification plan records what evidence will count.
