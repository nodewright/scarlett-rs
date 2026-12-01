# Solo bench baseline

**Read-only observation, 2026-11-29.** The owner connected the Scarlett Solo and confirmed a loopback cable is available. These observations are from the stock stack, before running project code. Card and bus numbers can change; rediscover them by VID:PID.

| Item | Observed | Planning consequence |
| --- | --- | --- |
| Host | Nobara `7.3.4-202.nobara.fc44.x86_64`; running config has `CONFIG_RUST=y`, `CONFIG_PREEMPT_DYNAMIC=y`; PREEMPT_RT, KASAN, PROVE_LOCKING and DEBUG_KMEMLEAK unset | A Rust-enabled host is available. Build a separate instrumented guest and verify the exact kernel/toolchain pair there. `vng` and `qemu-system-x86_64` were not found on this session’s PATH. |
| Bus and binding | `1235:8211`, `bcdDevice 6.45`; USB high speed (480 Mbit/s), `usb-0000:2f:00.3-4`, direct root-hub port on the observed USB tree; ALSA `USB` (card 2), `snd-usb-audio` on interfaces 0–2 | Stable test identity is the hardware ID plus descriptors, not `card2`. A direct USB root-hub connection alone does not prove the motherboard’s CPU/chipset routing. |
| Playback | Interface 1 alt 1, OUT `0x01`, synchronous isochronous **data**, `wMaxPacketSize=200`, `bInterval=1` | At high speed the service interval here is 125 µs. Check a maximum of 25 complete 8-byte stereo frames per packet on this altsetting. |
| Capture | Interface 2 alt 1, IN `0x81`, same type, packet limit and interval | Both directions were stopped. No actual packet cadence or clock drift was measured. See [ADR-010](../adrs/ADR-010-solo-clock-selection.md). |
| PCM | Both directions: 2 channels, `S32_LE`, 24 significant bits; ALSA lists 44.1, 48, 88.2, 96, 176.4 and 192 kHz | Validates the format/rate fixture for this unit. `FL FR` in the channel map does not establish the physical mic/guitar wiring; test isolation using separate inputs. |
| Vendor interface | Interface 3 alt 0, class/subclass/protocol `ff/01/20`; interrupt IN `0x83`, 64 bytes, `bInterval=1` | The [host lookup](verification.md#solo-vendor-interface-discovery--usb-05) finds the EP0 target in the cached configuration. |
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

The fixture's playback and capture `AS_GENERAL` descriptors link to USB streaming terminals `0x02` and `0x16`. Both terminal clock fields name selector `0x28`; its only input is source `0x29` on AudioControl interface 0. The [UAC2 descriptor layouts](https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/include/linux/usb/audio-v2.h#L65-L139) distinguish an output terminal's signal source from its clock source. Linux v7.3's [clock-frequency read](https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/clock.c#L529-L550) requests `CUR` with the sampling-frequency selector and a four-byte little-endian reply. Those fields give setup bytes `a1 01 00 01 00 29 04 00` for this fixture. This is a derived setup packet; no clock transfer was captured.

### Stock playback and duplex altsettings — 2026-12-02

On the same high-speed Solo (`1235:8211`, revision `0645`, port `7-4`), a [stock-driver reprobe](https://github.com/EpicBlackWolfZ/Scarlett-RS/pull/54#issuecomment-7329533369) at 00:34:57 CET logged firmware `1605`. The ALSA firmware control subsequently reported that cached value. No project driver was loaded.

At 00:57 CET, with kernel `7.3.4-202.nobara.fc44.x86_64`, `snd_usb_audio` low-latency mode enabled, and ALSA utils 1.2.16, six three-second runs used `hw:USB,0` directly. Playback was digital silence. Duplex added an independent capture client whose output was discarded. About one second into each run, the current sysfs `bAlternateSetting` values and ALSA stream/PCM reports agreed:

| Requested rate | Playback alone: interface 1 / 2 alt | Duplex: interface 1 / 2 alt | Active PCM rate from `hw_params` |
| --- | --- | --- | --- |
| 44,100 Hz | 1 / 0 | 1 / 1 | 44,100 Hz |
| 48,000 Hz | 1 / 0 | 1 / 1 | 48,000 Hz |
| 96,000 Hz | 1 / 0 | 1 / 1 | 96,000 Hz |

For each rate, run `aplay -D hw:USB,0 -t raw -c 2 -f S32_LE -r "$rate" -d 3 /dev/zero`; for duplex run `arecord -D hw:USB,0 -t raw -c 2 -f S32_LE -r "$rate" -d 3 /dev/null` concurrently. Read the active settings from `/sys/bus/usb/devices/7-4:1.{1,2}/bAlternateSetting` and compare `/proc/asound/USB/stream0` with `pcm0{p,c}/sub0/hw_params` under the same ALSA card. Rediscover the port and card on another attachment.

During playback alone, capture was stopped with its PCM closed and its interface at alt 0 in all three snapshots. Duplex showed both streams running in stereo `S32_LE`. All clients exited successfully without reporting an xrun. Afterward both interfaces returned to alt 0, both streams stopped, and the ALSA control contents matched their pre-test snapshot. These observations address active interfaces in [ADR-010](../adrs/ADR-010-solo-clock-selection.md); they do not supply individual USB packet lengths, timestamps or accumulated frame counts.

### Next bench session

1. Use the stock driver for playback-only and duplex traces as specified in ADR-010; keep packet metadata rather than recorded audio. Compare packet lengths and accumulated frame counts against the [active interface observations](#stock-playback-and-duplex-altsettings--2026-12-02).
2. Measure stock physical round-trip latency and xruns on the same port and graph that the candidate will use. Patch a line output to **input 2 in line mode**, keep direct monitoring off to avoid a feedback path, and use conservative levels. Record effective settings, load, levels and the full measurement distribution. Restore prior routing and controls afterward.
3. Inventory vendor operations using public references and observed behavior. Separate “readable”, “writable”, “persistent”, and “unknown”; leave undocumented capabilities unadvertised until verified. Skip persistent writes during discovery.
4. Reserve the guest exclusively for the Solo when testing the new driver. Exercise disconnect, teardown and rebind there before any host trial. No physical stream, passthrough, unbind, persistent write or benchmark was part of the planning inspection.

### Vendor control provenance — Solo Gen 3

Source for [P1-01/02](../specs/phase-1-clarifications.md): upstream Linux **v7.3**, [`sound/usb/mixer_scarlett2.c`][mixer], commit `c03c1a14507dfaf8b856c2608f9ac216021fc222` (blob `ed5fe746d4385631a71f715d6224b05651057e33`, SPDX `GPL-2.0`). The [USB ID table][id] selects `solo_gen3_info` for `1235:8211`; its [device entry][solo] selects the [Gen 3a config map][gen3a]. This identifies a source for the wire facts. It is not a trace of the distribution kernel or clearance to redistribute its implementation.

| Operation | What upstream reads | Evidence from this unit and remaining check |
| --- | --- | --- |
| Initialization and firmware | [Initialization][init] requests 24 bytes, starts interrupt notification handling, then issues commands `0` and `2`, each with sequence `1`. The second reply has an 84-byte payload; firmware is its little-endian `u32` at payload offset 8. | Stock ALSA reported `1605`. The exchange and interrupt ACKs have not been observed on the bench. |
| Air, input 1 | Gen 3a byte `0x09`, bit 0. | Stock Air control listed read/write; independent read, reversible change and readback pending. |
| Line/Inst, input 2 | Gen 3a byte `0x08`, bit 0. The Solo has **one** level switch, for the second physical input. | Stock input 2 control listed read/write; verify indexing and readback on the Solo. |
| Direct Monitor | Gen 3a byte `0x07`; Solo has the single-switch variant. | Stock control listed read/write. Do not assume the multi-mode control from the 2i2. |
| Easy Start / MSD | [Startup reads][startup] byte `0x04`. The stock driver can [hide the control][msd] when the mode is off. | No mixer control listed; actual status remains unknown here. A persistent change requires the separately confirmed setup operation; probe and profiles only read. |
| Hardware meters | A meter opcode in the shared driver does not establish Solo support. | No hardware-meter mixer control listed; no verified operation to advertise. |
| Interrupt notifications | The [Gen 3a table][notices] maps bits 0, 23 and 24 of the first little-endian word to command ACK, input-control change and direct-monitor change. The [callback][interrupt] checks for a successful eight-byte transfer. | The cached interrupt endpoint has a 64-byte maximum. No eight-byte notification or control state change was observed on the device. |

**First offline codec fixture:** [message framing][frame] uses a 16-byte little-endian header; [GET_DATA][get] carries a `u32` offset and `u32` byte count. The bit-sized read fetches one byte and extracts bit 0 for the first switch. For example, reading Air at sequence `0x1234` gives these **source-derived** bytes (no USB setup packet included):

```text
Request:       00 00 80 00 08 00 34 12 00 00 00 00 00 00 00 00 09 00 00 00 01 00 00 00
Reply, Air on: 00 00 80 00 01 00 34 12 00 00 00 00 00 00 00 00 01
```

For an ordinary read, check command, sequence, declared and transferred sizes, zero error and reserved word before interpreting the byte. [Upstream's response check][response] calls request sequence 1 / reply sequence 0 an initialization quirk, but the condition tests the numbers, not the command or initialization phase. The [offline codec](verification.md#ordinary-solo-configuration-reads--usb-05) requires an exact match even after a sequence wrap. Physical readback and licensing review remain open.

The [Gen 3a map][gen3a] and [bit unpacking][get] select bit 0 for Air and input level: a synthetic `0xfe` therefore means Air off or Line, depending on the outstanding read. Direct Monitor and MSD instead occupy whole bytes. Upstream exposes [Solo Direct Monitor][monitor-bool] and [MSD][msd-bool] as boolean controls. The [switch decoder](verification.md#solo-switch-readback--usb-05) reports off/on only for bytes `0`/`1` on those two registers; other values are unknown. This is a conservative reporting rule, not evidence that firmware cannot return other values.

The [EP0 helpers][ep0] use **class/interface** requests on the resolved vendor interface, with `wValue=0`. The [request numbers][ep0-codes] distinguish the initial unframed read (`0`), sending a framed command (`2`), and reading the framed reply (`3`). For the Air fixture above and vendor interface 3, the derived setup bytes are `21 02 00 00 03 00 18 00` to send and `a1 03 00 00 03 00 11 00` to receive. These are setup packets for the documented messages, not observed traffic.

The [upstream lookup][fc-interface] obtains the interface number and endpoint geometry from the vendor interface. The host lookup recognizes the default altsetting and endpoint profile in the [cached configuration](../../crates/audio-core/tests/fixtures/solo-0645-config.bin); a different or ambiguous profile supplies no EP0 target.

**Packed switch writes:** the [Gen 3a map][gen3a] assigns one bit each to Air and Line/Inst. Upstream [reads the byte before updating that bit][update-bit]. The [`SET_DATA` opcode][set-op] is `0x00800001`; its [payload][set-data] is a little-endian `u32` offset, `u32` byte count, then the new byte. In the [offline fixture](../../crates/audio-core/tests/packed_switch_write.rs), a successful Air read at sequence `0x1234` returns `a4`. Enabling Air at write sequence `0x5678` gives the frame `01 00 80 00 09 00 78 56 00 00 00 00 00 00 00 00 09 00 00 00 01 00 00 00 a5`. This is a source-derived vector. The stock driver handles activation and its delayed save separately; the encoder only prepares the upload.

[mixer]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c
[id]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L2474
[solo]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L1699-L1710
[gen3a]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L699-L720
[init]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L8812-L8868
[startup]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L8955-L8985
[msd]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L7627-L7641
[frame]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L2564-L2603
[get]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L2728-L2805
[response]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L2663-L2713
[notices]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L470-L475
[interrupt]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L8534-L8591
[ep0]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L2587-L2603
[ep0-codes]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L2518-L2520
[monitor-bool]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L7232-L7247
[msd-bool]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L7581-L7625
[fc-interface]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L8743-L8774
[set-op]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L2538
[set-data]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L2807-L2827
[update-bit]: https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/mixer_scarlett2.c#L2947-L2988
