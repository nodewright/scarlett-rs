# Scarlett-RS

Scarlett-RS is building a Rust USB/ALSA driver, `scarlettctl`, and a GPUI control surface with a dry-input guitar tuner for the Focusrite Scarlett Solo 3rd Gen. The target is daily live guitar and recording through PipeWire and Ardour on Nobara.

## Where we are — 2026-12-07

The host libraries have passed verification and short audio runs work in a synthetic guest. On the physical Solo, the measured baseline still uses the stock driver. The custom driver is not ready for daily recording.

| [Milestone](https://github.com/nodewright/scarlett-rs/milestones) | Demonstrated | What still prevents sign-off |
| --- | --- | --- |
| M1 · Host core (5/8 items closed) | The ABI wire formats, playback pacing and FIFO progress are checked. The [workstation gate on `eeb7ff7`](https://github.com/nodewright/scarlett-rs/pull/148#issuecomment-7467045268) passed 108 Kani harnesses with 99.59% ordinary-test production line coverage. | Kernel buffer ownership, guest qualification and control dispatch. |
| M2 · Guest controls and telemetry (0/3) | A [synthetic idle guest](https://github.com/nodewright/scarlett-rs/issues/72#issuecomment-7477582504) restored three controls and retained the detached telemetry mapping over 100 attach/suspend/resume/unplug cycles using a comparison BIOS. | Candidate probe and stock reclaim on the real Solo, the guest control interface and telemetry qualification. |
| M3 · Duplex and qualification (0/3) | At 48 kHz / 32 frames, a [four-second synthetic duplex control](https://github.com/nodewright/scarlett-rs/issues/76#issuecomment-7476614945) delivered 192,000 ordered frames each way. [Physical stock loopback](docs/planning/hardware-baseline.md#stock-analog-round-trip-latency--2026-12-02) and [stock reclaim](https://github.com/nodewright/scarlett-rs/issues/70#issuecomment-7425223514) were measured separately. | In the same guest experiment two 30-minute attempts lost capture frames at 69 s and 49 s. Clean 30-minute runs at 48/32 and 96/32, followed by physical candidate qualification, remain open. |
| M4 · Recording and live guitar (0/4) | The saved stock DI plays with and without NAM; the player preferred 48 kHz / 128 frames. The first [live-guitar CLI switch](docs/planning/verification.md#simulated-live-guitar-switch--app-03) runs against a simulated Solo. | Repeatable stock measurements, live control and routing adapters, remaining profiles, GUI/tuner, candidate comparison and distribution review. |

These are closed issue counts, not percentages of engineering effort. The [verification register](docs/planning/verification.md) records what each check covers. The [December 7 hosted run](https://github.com/nodewright/scarlett-rs/actions/runs/47742492959) did not start because of the account billing/spending limit; the M1 result above is from the workstation.

## Start here

1. [Next up: December 7–14](docs/planning/roadmap.md#next-up-december-714-2026) — short guest driver experiments, the stock Ardour reference, and live-guitar controls. The roadmap also lists the milestone exit criteria.
2. [Hardware baseline](docs/planning/hardware-baseline.md) — what this Solo actually reports, how to reproduce the observations, and which measurements are still needed.
3. [Verification plan](docs/planning/verification.md) — SPEC-004 obligations, evidence boundaries, and bench release criteria.
4. [ADR-010: Solo clock selection](docs/adrs/ADR-010-solo-clock-selection.md) and [Phase 1 clarifications](docs/specs/phase-1-clarifications.md) — decisions from the review. In particular, do not build playback around mandatory capture feedback.
5. [Architecture and project boundaries](docs/architecture.md) · [Ardour/NAM reference session](docs/guides/ardour-nam-rig.md) — record a dry DI, monitor the processed guitar, and compare stock and candidate on the same hardware.
6. [Vendor provenance and licensing](docs/planning/vendor-provenance-and-licensing.md) — upstream revision inventory, clean-room module map, and pre-distribution gates ([#81](https://github.com/nodewright/scarlett-rs/issues/81)).

## Build and verify

To try the profile without opening an audio device or Ardour:

```sh
cargo run --frozen -p scarlettctl -- profile live-guitar --simulate
cargo run --frozen -p scarlettctl -- profile live-guitar --simulate route-failure
```

The first command reports the effective settings. The second deliberately exits unsuccessfully and reports whether the starting settings were restored.

With the **stock** Solo and the reference Ardour session running, `cargo run --frozen -p scarlettctl -- status` reads the real controls, graph clock and guitar links. Exit 0 means these observations match the 48 kHz / 128-frame reference. A difference, incomplete observation, or lost attachment exits nonzero. The [observation boundaries](docs/planning/verification.md#read-only-stock-guitar-status--app-03) describe the supported wiring. The command does not start a stream, change the graph or authorize a profile write.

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

The [read-only hosted check](https://github.com/nodewright/scarlett-rs/actions/runs/47893427930) confirmed GitHub links the private toolchain package to this public repository. [#142](https://github.com/nodewright/scarlett-rs/issues/142) tracks the first trusted publication and successful full verification under the renamed owner.

The private package `ghcr.io/nodewright/scarlett-rs-ci` is provisioned from [the Dockerfile](ci/toolchain/Dockerfile), [installer](ci/toolchain/install.sh), [extraction toolchain recipe](ci/toolchain/install-extractor.sh) and version manifests. Only these inputs are sent to the builder. The recipe uses a digest-pinned Linux/amd64 base and checksum-verified release binaries. `task lint-container` runs pinned Hadolint and checks the base digest. `task verify` includes this check locally and in CI (native prerequisites also include ShellCheck). Product builds use exact stable Rust. Kani and Charon use their own pinned compilers only for verification; Aeneas's matching Lean libraries are isolated from the project's Lean toolchain. `task install-model-tools` provisions these dependencies on a native development machine.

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
| [ADR-014: Solo-first delivery](docs/adrs/ADR-014-solo-first-delivery.md) | SPEC-001 ABI-02/05 · SPEC-003 APP-01–05 · SPEC-004 VER-04/05 |
| [ADR-015: Live-guitar profile switch](docs/adrs/ADR-015-live-guitar-profile-switch.md) | [SPEC-003 APP-03](docs/specs/SPEC-003-studio-workflows.md#live-guitar-switch--app-03) |

The [source history](docs/architecture.md#sources-and-precedence) identifies the original baseline and its subsequent amendments.

## Licensing & Trademarks

- **Workspace crates** (`crates/audio-proto`, `crates/audio-core`, `crates/tuner-dsp`, `app/scarlettctl`) are dual-licensed under **`MIT OR Apache-2.0`** ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)). When linked into the Linux kernel build (`scarlett_policy.o`), kernel builds elect the `MIT` terms for `GPL-2.0-only` compatibility; userspace crates (including a planned `Apache-2.0` GPUI surface) may use either license.
- **Linux kernel module files** under `driver/` carry **`GPL-2.0-only`** ([LICENSE-GPL-2.0](LICENSE-GPL-2.0), [driver/snd-scarlett-rs/LICENSE](driver/snd-scarlett-rs/LICENSE)).

Scarlett-RS is an independent, unofficial open-source project and is not affiliated with, endorsed by, or sponsored by Focusrite Audio Engineering Ltd. "Focusrite" and "Scarlett" are registered trademarks of Focusrite Audio Engineering Ltd., used strictly to identify hardware compatibility.
