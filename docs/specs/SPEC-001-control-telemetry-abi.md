# SPEC-001 — Control ABI and telemetry

**Accepted baseline:** original SPEC-001; ADR-001/004/010. Target: `crates/audio-proto`, `/dev/scarlett0`, and their kernel/userspace consumers. [Evidence and status](../planning/verification.md).

| ID | Observable contract | Required checks |
| --- | --- | --- |
| ABI-01 | Wire types are pointer-free, allocation-free `no_std`, `repr(C)` with explicit initialized padding. Magic `0x5343_5253`, version `0x0001_0000`. Reject incompatible headers before interpreting data. | Compile-time size/alignment/offset assertions, Kani initialization checks and mismatch fixtures. |
| ABI-02 | `IOC_GET_INFO` returns magic/version, transport, VID/PID, caps, active rate/packing/period. `DeviceCaps(u64)` bits 0–4 identify Air, Inst, Direct Monitor, MSD and meters; bits 16–20 reserve preamp gain, switchable phantom, variable Z, re-amp and DSP. Advertise only established support. | Prove capability rejection preserves state and issues no write; test client behavior on absent and unknown bits. |
| ABI-03 | `IOC_GET_CONTROLS` reports verified control state. `IOC_SET_CONTROL` takes `u32` ID/value and two reserved `u32`s. Unsupported → `EOPNOTSUPP`; invalid value → `EINVAL`. `IOC_SET_STREAM_TUNING` accepts packing 1/2/4 and queue depth while idle; running → `EBUSY`, no change. | Extract/check pure dispatch; test actual ioctl mapping, side effects and error paths. |
| ABI-04 | `IOC_RESET_TELEMETRY` atomically resets resettable counters. One read-only, 4096-byte shared mapping exposes RX/TX and xrun counts, intervals, 16 histogram buckets, scaled ppm, Q16.16 feedback, Q31 input peaks and lifecycle state. No lock in the IRQ update or syscall per UI frame. Distinguish unavailable from measured feedback. | Prove initialization; specify snapshot consistency before selecting atomics. Model concurrent RX/TX/reset/read and check mapping lifetime at disconnect; profile update cost (<50 ns target). |
| ABI-05 | Adding IronWave capabilities preserves Phase 1 binary compatibility and hides transport-inapplicable controls. | Old-client/layout fixtures, synthetic second transport and UI/CLI conformance. |

**Before ABI freeze:** settle endian/offsets, histogram boundaries, reserved-byte input policy, version negotiation, permissible queue depths, reset epochs and mapping lifetime. These are design dependencies, not properties established by the existing hardware inventory.
