# Scarlett-RS

Phase 1 is a Rust audio stack for the Focusrite Scarlett Solo 3rd Gen: a Linux USB/ALSA driver, `scarlettctl`, and a native GPUI control surface with a guitar tuner. Phase 2 is IronWave, a custom PCIe audio interface. The shared control ABI, capability-driven tools, and audio core are the bridge between them.

**Status (2026-11-29):** planning baseline. The Solo has been identified on the target workstation using the stock driver. There is no project driver, proof result, or measured round-trip latency yet.

## Start here

1. [Delivery roadmap](docs/planning/roadmap.md) — first work item, milestone dependencies, and what finishes each milestone.
2. [Hardware baseline](docs/planning/hardware-baseline.md) — what this Solo actually reports, how to reproduce the observations, and which measurements are still needed.
3. [Verification plan](docs/planning/verification.md) — SPEC-004 obligations, evidence boundaries, and bench release criteria.
4. [ADR-010: Solo clock selection](docs/adrs/ADR-010-solo-clock-selection.md) and [Phase 1 clarifications](docs/specs/phase-1-clarifications.md) — decisions from the review. In particular, do not build playback around mandatory capture feedback.

## Original plans

| Baseline v1.0 document | Use it for |
| --- | --- |
| [01 — System Architecture](Scarlett-RS%20%26%20IronWave%20-%20Architecture%2C%20SPECs%20%26%20ADRs/01%20-%20System%20Architecture_%20Scarlett-RS%20%26%20IronWave.docx) | Layers, target workstation, workspace layout, M1–M5 |
| [02 — Technical & Formal Verification SPECs](Scarlett-RS%20%26%20IronWave%20-%20Architecture%2C%20SPECs%20%26%20ADRs/02%20-%20Technical%20%26%20Formal%20Verification%20SPECs.docx) | SPEC-001 ABI, SPEC-002 USB/control, SPEC-003 applications, SPEC-004 verification and release metrics |
| [03 — Architecture Decision Records](Scarlett-RS%20%26%20IronWave%20-%20Architecture%2C%20SPECs%20%26%20ADRs/03%20-%20Architecture%20Decision%20Records%20%28ADRs%29.docx) | Accepted ADR-001–009, including stock firmware, kernel isolation, and transport reuse |

The originals are preserved as imported. Read them together with the linked amendments; the roadmap orders the work and the verification plan records what evidence will count.
