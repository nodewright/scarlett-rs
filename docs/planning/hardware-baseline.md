# Solo bench baseline

**Read-only observation, 2026-11-29.** The owner connected the Scarlett Solo and confirmed a loopback cable is available. These observations are from the stock stack, before running project code. Card and bus numbers can change; rediscover them by VID:PID.

| Item | Observed | Planning consequence |
| --- | --- | --- |
| Host | Nobara `7.3.4-202.nobara.fc44.x86_64`; running config has `CONFIG_RUST=y`, `CONFIG_PREEMPT_DYNAMIC=y`; PREEMPT_RT, KASAN, PROVE_LOCKING and DEBUG_KMEMLEAK unset | A Rust-enabled host is available. Build a separate instrumented guest and verify the exact kernel/toolchain pair there. `vng` and `qemu-system-x86_64` were not found on this session’s PATH. |
| Bus and binding | `1235:8211`, `bcdDevice 6.45`; USB high speed (480 Mbit/s), `usb-0000:2f:00.3-4`, direct root-hub port on the observed USB tree; ALSA `USB` (card 2), `snd-usb-audio` on interfaces 0–2 | Stable test identity is the hardware ID plus descriptors, not `card2`. A direct USB root-hub connection alone does not prove the motherboard’s CPU/chipset routing. |
| Playback | Interface 1 alt 1, OUT `0x01`, synchronous isochronous **data**, `wMaxPacketSize=200`, `bInterval=1` | At high speed the service interval here is 125 µs. Check a maximum of 25 complete 8-byte stereo frames per packet on this altsetting. |
| Capture | Interface 2 alt 1, IN `0x81`, same type, packet limit and interval | Both directions were stopped. No actual packet cadence or clock drift was measured. See [ADR-010](../adrs/ADR-010-solo-clock-selection.md). |
| PCM | Both directions: 2 channels, `S32_LE`, 24 significant bits; ALSA lists 44.1, 48, 88.2, 96, 176.4 and 192 kHz | Validates the format/rate fixture for this unit. `FL FR` in the channel map does not establish the physical mic/guitar wiring; test isolation using separate inputs. |
| Vendor interface | Interface 3, vendor-specific; interrupt IN `0x83`, 64 bytes | Investigate notifications independently from audio clocking. |
| Stock controls | Stock ALSA reports firmware value `1605`; Air, input 2 Line/Inst, Direct Monitor, phantom power and phantom persistence are listed read/write | No control was changed. No MSD or hardware-meter mixer control was listed; this does **not** prove the protocol lacks them. A listed phantom switch does not expand the Phase 1 product scope. |

### Reproduce the inspection

```sh
uname -r
zgrep -E 'CONFIG_(RUST|PREEMPT|KASAN|PROVE_LOCKING|DEBUG_KMEMLEAK)' /proc/config.gz
lsusb -d 1235:8211
lsusb -t
lsusb -v -d 1235:8211
cat /proc/asound/cards
cat /proc/asound/USB/stream0
amixer -c USB contents
```

`lsusb -v` warned that it could not open the device; the cached configuration descriptors were visible. The separate `/proc/asound/.../stream0` report corroborates sync type, format, rate list and interval. A successfully listed ALSA control is evidence about the stock driver, not a validation of our future control codec.

### Configuration fixture

[`solo-0645-config.bin`](../../crates/audio-core/tests/fixtures/solo-0645-config.bin) is the stock unit’s complete 271-byte configuration read from cached sysfs `descriptors`, excluding the preceding 18-byte device descriptor. It has string **indices**, no string descriptors or serial number. SHA-256: `f69e3ba44fcc9d6b7e4d87e214e2c11d1b1205d8456cf6bed376a2e24ba35124`. The public walker test reads this same fixture offline.

### Next bench session

1. Use the stock driver for playback-only and duplex traces as specified in ADR-010; keep packet metadata rather than recorded audio. Establish whether playback alone opens capture.
2. Measure stock physical round-trip latency and xruns on the same port and graph that the candidate will use. Patch a line output to **input 2 in line mode**, keep direct monitoring off to avoid a feedback path, and use conservative levels. Record effective settings, load, levels and the full measurement distribution. Restore prior routing and controls afterward.
3. Inventory vendor operations using public references and observed behavior. Separate “readable”, “writable”, “persistent”, and “unknown”; leave undocumented capabilities unadvertised until verified. Skip persistent writes during discovery.
4. Reserve the guest exclusively for the Solo when testing the new driver. Exercise disconnect, teardown and rebind there before any host trial. No physical stream, passthrough, unbind, persistent write or benchmark was part of the planning inspection.
