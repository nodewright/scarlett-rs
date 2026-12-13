# SPEC-001 — Control ABI and telemetry

**Accepted baseline:** original SPEC-001; ADR-001/004/010 and [ADR-013](../adrs/ADR-013-telemetry-publication.md). Target: `crates/audio-proto`, `/dev/scarlett0`, and their kernel/userspace consumers. [Evidence and status](../planning/verification.md).

| ID | Observable contract | Required checks |
| --- | --- | --- |
| ABI-01 | Wire types are pointer-free, allocation-free `no_std`, `repr(C)` with explicit initialized padding. Magic `0x5343_5253`, version `0x0001_0000`. Reject incompatible headers before interpreting data. | Compile-time size/alignment/offset assertions, Kani initialization checks and mismatch fixtures. |
| ABI-02 | `IOC_GET_INFO` returns magic/version, transport, VID/PID, caps, active rate/packing/period. `DeviceCaps(u64)` bits 0–4 identify Air, Inst, Direct Monitor, MSD and meters; bits 16–20 reserve preamp gain, switchable phantom, variable Z, re-amp and DSP. Advertise only established support. | Prove capability rejection preserves state and issues no write; test client behavior on absent and unknown bits. |
| ABI-03 | `IOC_GET_CONTROLS` reports verified control state. `IOC_SET_CONTROL` takes `u32` ID/value and two reserved `u32`s. Unsupported → `EOPNOTSUPP`; invalid value → `EINVAL`. `IOC_SET_STREAM_TUNING` accepts packing 1/2/4 and queue depth while idle; running → `EBUSY`, no change. | Extract/check pure dispatch; test actual ioctl mapping, side effects and error paths. |
| ABI-04 | `IOC_RESET_TELEMETRY` atomically resets resettable counters. One read-only, 4096-byte shared mapping exposes RX/TX and xrun counts, intervals, 16 histogram buckets, scaled ppm, Q16.16 feedback, Q31 input peaks and lifecycle state. No lock in the IRQ update or syscall per UI frame. Distinguish unavailable from measured feedback. | Prove initialization; specify snapshot consistency before selecting atomics. Model concurrent RX/TX/reset/read and check mapping lifetime at disconnect; profile update cost (<50 ns target). |
| ABI-05 | Preserve v1 binary compatibility as capabilities evolve. Keep published assignments; hide inapplicable controls. | Replay frozen client/layout fixtures against Solo, absent and unknown capability/validity masks; require CLI/UI conformance. No second transport is required ([ADR-014](../adrs/ADR-014-solo-first-delivery.md)). |

### ABI-04 — Publication, reset and disconnect

1. RX and TX maintain separate counters. One publisher outside IRQ context assembles the page. A successful read sees a single complete publication from one reset epoch; the two directions need not have been sampled at the same instant. A reader racing publication retries or reports no fresh sample.
2. Acknowledge a successful reset only after publication of the new epoch. No successful sample combines fields from different reset epochs.
3. Publish one final `Detached` snapshot before teardown completes. Existing read-only mappings retain that snapshot until their last unmap. New mappings and hardware operations fail after disconnect; replug uses a new page.

### ABI-01/05 — Compatible readers and writers

Use little-endian fields and immutable published offsets. Minor versions are append-only and require a checked size; reject incompatible majors before interpreting data. Producers zero reserved bytes, readers ignore unknown output bits and writers reject unknown input flags. An explicit validity bit distinguishes an unavailable metric from a valid zero.

### ABI v1.0 numeric tables — accepted

The project owner [accepted](https://github.com/nodewright/scarlett-rs/issues/66#issuecomment-7387734210) [revision 1](https://github.com/nodewright/scarlett-rs/issues/66#issuecomment-7348193932) on 2026-12-03. Offsets below are decimal bytes from the start of each object. Integers are little-endian `u32` unless indicated otherwise.

Every output starts with `0 magic=0x53435253`, `4 version=0x00010000`, `8 defined_bytes`, `12 flags=0`. Before decoding known fields, check magic, major, minimum defined prefix and enclosing extent. Ignore unknown output flags, validity bits, capability bits and appended fields. Producers zero unused fields, padding and space after `defined_bytes`.

| Output | Fixed extent | v1.0 defined bytes | Fields after header |
|---|---:|---:|---|
| `DeviceInfo` | 64 | 48 | `16 transport` (1 USB, 2 PCIe), `20 vid:u16`, `22 pid:u16`, `24 caps:u64`, `32 active_rate_hz`, `36 active_nr_packs`, `40 active_period_frames`, `44 valid`. Valid bits 0=USB IDs, 1=rate, 2=packing, 3=period. PCIe does not synthesize USB identity or packing. |
| `ControlState` | 32 | 24 | `16 verified`, `20 values`: bits 0 Air enabled, 1 input-2 Inst enabled, 2 Direct Monitor enabled, 3 MSD **disabled**. A value bit means nothing unless its verified bit is set. Capability, verification and value are separate. |
| `TelemetryPage` | 4096 | 272 | Shared read-only, mmap offset 0. Page alignment is a mapping requirement. All `u64` wire fields have offsets divisible by 8. |

| Telemetry offset | Type and meaning |
|---:|---|
| 16, 24 | `u64 generation`, `u64 reset_epoch`. Generation is attachment-local, even when stable, odd during writes. A successful read must validate the same stable generation around the entire copy. No sequence reuse across an outstanding reader is assumed; preventing wrap/ABA is an implementation proof obligation. |
| 32, 36 | `driver_state`, `valid`. States: 0 Detached, 1 Probing, 2 Idle, 3 Prepared, 4 Running, 5 Suspending, 6 Recovering, 7 Faulted, 8 Stopping, 9 Suspended, 10 Disconnecting. Map explicitly; never cast a Rust enum to the wire. Unknown output states display as unknown. |
| 40, 48, 56, 64 | `u64` completed RX URBs, completed TX URBs, capture xruns, playback xruns. Valid bits 0/1 qualify the two USB counts; valid bits 2/3 qualify xrun counts. |
| 72, 80, 88, 96 | `u64` last/min/max/mean consecutive RX completion interval in ns (mean rounded down). Valid bit 4 covers the interval group. Use host monotonic timestamps; no interval across a reset, stop/start or missing predecessor. |
| 104..231 | Sixteen `u64` RX jitter bucket counts at `104+8*i`, `i=0..15`. Valid bit 5. Sample = absolute deviation in ns of a consecutive host completion interval from the scheduled elapsed service time for that interval. Require a known contiguous schedule; a grouped URB timestamp is not a packet timestamp. |
| 232, 236, 240 | `i32 drift_millippm` (1/1000 ppm vs `CLOCK_MONOTONIC_RAW`, positive = device faster), `nominal_frames_per_microframe_q16_16`, `measured_frames_per_microframe_q16_16`. Independent valid bits 6/7/8. A programmed nominal rate cannot set measured-valid. |
| 244, 248 | `i32` nonnegative saturating Q31 input-1/input-2 peak magnitude for the publication window, independent valid bits 9/10. No new sample → unavailable, not a measured zero. |
| 252, 256, 264 | `reserved:u32=0`; `u64` capture/playback attachment-lifetime xrun totals, valid bits 11/12. `56/64` are resettable per-epoch counts. Lifetime totals survive reset but not a new attachment. |

Epoch counts, interval statistics and histogram reset for the new epoch. Validity denotes a supported/available observation, including a real counted zero. No pre-reset interval or peak may be relabelled as a new-epoch observation. Per-attachment counts should saturate rather than silently wrap; generation and epoch identity are separate.

**RX jitter histogram (ns):** lower-inclusive edges for bins 0..15 are **0, 5000, 10000, 15000, 20000, 30000, 40000, 60000, 80000, 100000, 125000, 160000, 200000, 250000, 375000, 500000**. The next edge is upper-exclusive; bin 15 is unbounded. Exactly 5 µs goes in bin 1 and exactly 500 µs in bin 15. Test both sides of every boundary. Unavailable jitter is not bucket 0.

| Input | Size | Offsets and allowed values |
|---|---:|---|
| `ControlCmd` | 16 | `0 control_id`, `4 value`, `8 reserved0=0`, `12 reserved1=0`. IDs 1 Air, 2 Inst, 3 Direct Monitor, values 0/1. This ordinary setter cannot persist an MSD change; any explicit same-attachment confirmation interface is separate. |
| `StreamTuning` | 16 | `0 nr_packs`, `4 queue_depth`, `8 input_flags=0`, `12 reserved=0`. For **each** packing 1, 2 or 4, depth is **4, 5 or 6 outstanding URBs per active direction**. `0` is not automatic. This bounds admission and does not promise zero xruns. Unsupported transport → no USB tuning. Only apply the whole pair while idle. |
| Reset | 0 | No payload or input flags; acknowledge after the new epoch publication under ADR-013. |

Fixed v1 GET copy extents prevent an older buffer from receiving a larger copy. An append-only minor may use the remaining envelope and raise `defined_bytes`; once an ioctl envelope is full, use a separately sized request and retain the old one. A minor cannot reinterpret v1 fields or enlarge the old ioctl copy. Old producers never silently accept new input flags or IDs.

### Linux ioctl request numbers and dispatch errors — #71

The `/dev/scarlett0` miscellaneous character device uses the standard `<uapi/asm-generic/ioctl.h>` 32-bit encoding (`dir:2 | size:14 | type:8 | nr:8`) with dedicated type byte `0xBC` (unallocated in upstream Linux `v7.3` `Documentation/userspace-api/ioctl/ioctl-number.rst`; sequence `0x00` is reserved/unused).

| Command | Macro | Hex code | Input (B) | Output (B) | Write mode required |
| --- | --- | --- | ---: | ---: | --- |
| `IOC_GET_INFO` | `_IOR(0xBC, 0x01, [u8; 64])` | `0x8040_BC01` | 0 | 64 | No (`O_RDONLY` allowed) |
| `IOC_GET_CONTROLS` | `_IOR(0xBC, 0x02, [u8; 32])` | `0x8020_BC02` | 0 | 32 | No (`O_RDONLY` allowed) |
| `IOC_SET_CONTROL` | `_IOW(0xBC, 0x03, [u8; 16])` | `0x4010_BC03` | 16 | 0 | Yes |
| `IOC_SET_STREAM_TUNING` | `_IOW(0xBC, 0x04, [u8; 16])` | `0x4010_BC04` | 16 | 0 | Yes |
| `IOC_RESET_TELEMETRY` | `_IO(0xBC, 0x05)` | `0x0000_BC05` | 0 | 0 | Yes |

No persistent MSD / Easy Start disable ioctl is assigned in v1.0 ordinary dispatch.

Unified host dispatch evaluates preconditions in exact precedence order against `<uapi/asm-generic/errno*.h>` without device I/O, sequence allocation, or state mutation on rejection:

1. Unrecognized command number → `ENOTTY` (`-25`).
2. Wrong input payload length for the decoded command → `EINVAL` (`-22`).
3. Mutating command (`IOC_SET_CONTROL`, `IOC_SET_STREAM_TUNING`, `IOC_RESET_TELEMETRY`) on a read-only fd → `EACCES` (`-13`).
4. Absent attachment or either stream owner in `Detached` or `Disconnecting` → `ENODEV` (`-19`).
5. Invalid `ControlCmd` (including unknown ID such as MSD ID `4`, value `> 1`, or nonzero reserved words) or invalid `StreamTuning` → `EINVAL` (`-22`).
6. Either stream owner in `Faulted` → `EIO` (`-5`).
7. Operational phase check: either owner in `Probing`, `Suspending`, or `Suspended` → `EBUSY` (`-16`); `IOC_SET_STREAM_TUNING` additionally requires both directions in `Idle` (otherwise `EBUSY`, `-16`).
8. Capability / device mismatch (`!control.supported_by(caps)` on `IOC_SET_CONTROL`, or unmatched Solo USB IDs/speed on `IOC_GET_INFO`) → `EOPNOTSUPP` (`-95`), consuming zero sequences and issuing zero transfers.
9. `IOC_SET_CONTROL` readback outcomes: matched `Observed(enabled)` → success; mismatched `Observed(!enabled)` → `EREMOTEIO` (`-121`); incomplete or noncanonical `Unknown` → `EPROTO` (`-71`).
10. `IOC_RESET_TELEMETRY` generation/epoch exhaustion or odd predecessor (`Publication::Reset.next == None`) → `EOVERFLOW` (`-75`), leaving `(generation, epoch)` unchanged; otherwise update `(generation, epoch)` only after publication succeeds.

**Verification:** check layout, initialization, reserved/unknown fields, queue boundaries and old/new fixtures on production wire code in [#66](https://github.com/nodewright/scarlett-rs/issues/66), and Linux request numbers and unified host error dispatch in [#71](https://github.com/nodewright/scarlett-rs/issues/71). Model concurrent publication/reset/read/unplug and separately exercise mapped disconnect, `copy_from_user`/`copy_to_user`, and IRQ cost on the implementation. Table acceptance does not publish or qualify the kernel mapping.
