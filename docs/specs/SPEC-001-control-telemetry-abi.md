# SPEC-001 — Control ABI and telemetry

**Accepted baseline:** original SPEC-001; ADR-001/004/010 and [ADR-013](../adrs/ADR-013-telemetry-publication.md). Target: `crates/audio-proto`, `/dev/scarlett0`, and their kernel/userspace consumers. [Evidence and status](../planning/verification.md).

| ID | Observable contract | Required checks |
| --- | --- | --- |
| ABI-01 | Wire types are pointer-free, allocation-free `no_std`, `repr(C)` with explicit initialized padding. Magic `0x5343_5253`, version `0x0001_0000`. Reject incompatible headers before interpreting data. | Compile-time size/alignment/offset assertions, Kani initialization checks and mismatch fixtures. |
| ABI-02 | `IOC_GET_INFO` returns magic/version, transport, VID/PID, caps, active rate/packing/period. `DeviceCaps(u64)` bits 0–4 identify Air, Inst, Direct Monitor, MSD and meters; bits 16–20 reserve preamp gain, switchable phantom, variable Z, re-amp and DSP. Advertise only established support. | Prove capability rejection preserves state and issues no write; test client behavior on absent and unknown bits. |
| ABI-03 | `IOC_GET_CONTROLS` reports verified control state. `IOC_SET_CONTROL` takes `u32` ID/value and two reserved `u32`s. Unsupported → `EOPNOTSUPP`; invalid value → `EINVAL`. `IOC_SET_STREAM_TUNING` accepts packing 1/2/4 and queue depth while idle; running → `EBUSY`, no change. | Extract/check pure dispatch; test actual ioctl mapping, side effects and error paths. |
| ABI-04 | `IOC_RESET_TELEMETRY` atomically resets resettable counters. One read-only, 4096-byte shared mapping exposes RX/TX and xrun counts, intervals, 16 histogram buckets, scaled ppm, Q16.16 feedback, Q31 input peaks and lifecycle state. No lock in the IRQ update or syscall per UI frame. Distinguish unavailable from measured feedback. | Prove initialization; specify snapshot consistency before selecting atomics. Model concurrent RX/TX/reset/read and check mapping lifetime at disconnect; profile update cost (<50 ns target). |
| ABI-05 | Adding IronWave capabilities preserves Phase 1 binary compatibility and hides transport-inapplicable controls. | Old-client/layout fixtures, synthetic second transport and UI/CLI conformance. |

### ABI-04 — Publication, reset and disconnect

1. RX and TX maintain separate counters. One publisher outside IRQ context assembles the page. A successful read sees a single complete publication from one reset epoch; the two directions need not have been sampled at the same instant. A reader racing publication retries or reports no fresh sample.
2. Acknowledge a successful reset only after publication of the new epoch. No successful sample combines fields from different reset epochs.
3. Publish one final `Detached` snapshot before teardown completes. Existing read-only mappings retain that snapshot until their last unmap. New mappings and hardware operations fail after disconnect; replug uses a new page.

### ABI-01/05 — Compatible readers and writers

Use little-endian fields and immutable published offsets. Minor versions are append-only and require a checked size; reject incompatible majors before interpreting data. Producers zero reserved bytes, readers ignore unknown output bits and writers reject unknown input flags. An explicit validity bit distinguishes an unavailable metric from a valid zero.

**Before ABI freeze:** review the exact offset, histogram-edge and queue-depth tables. Check layout, initialization and old-client fixtures. Model concurrent publication/reset/read/unplug and separately exercise mapped disconnect and IRQ cost on the implementation.
