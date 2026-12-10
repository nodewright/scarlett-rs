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

On the same high-speed Solo (`1235:8211`, revision `0645`, port `7-4`), a [stock-driver reprobe](https://github.com/nodewright/scarlett-rs/pull/54#issuecomment-7329533369) at 00:34:57 CET logged firmware `1605`. The ALSA firmware control subsequently reported that cached value. No project driver was loaded.

At 00:57 CET, with kernel `7.3.4-202.nobara.fc44.x86_64`, `snd_usb_audio` low-latency mode enabled, and ALSA utils 1.2.16, six three-second runs used `hw:USB,0` directly. Playback was digital silence. Duplex added an independent capture client whose output was discarded. About one second into each run, the current sysfs `bAlternateSetting` values and ALSA stream/PCM reports agreed:

| Requested rate | Playback alone: interface 1 / 2 alt | Duplex: interface 1 / 2 alt | Active PCM rate from `hw_params` |
| --- | --- | --- | --- |
| 44,100 Hz | 1 / 0 | 1 / 1 | 44,100 Hz |
| 48,000 Hz | 1 / 0 | 1 / 1 | 48,000 Hz |
| 96,000 Hz | 1 / 0 | 1 / 1 | 96,000 Hz |

For each rate, run `aplay -D hw:USB,0 -t raw -c 2 -f S32_LE -r "$rate" -d 3 /dev/zero`; for duplex run `arecord -D hw:USB,0 -t raw -c 2 -f S32_LE -r "$rate" -d 3 /dev/null` concurrently. Read the active settings from `/sys/bus/usb/devices/7-4:1.{1,2}/bAlternateSetting` and compare `/proc/asound/USB/stream0` with `pcm0{p,c}/sub0/hw_params` under the same ALSA card. Rediscover the port and card on another attachment.

During playback alone, capture was stopped with its PCM closed and its interface at alt 0 in all three snapshots. Duplex showed both streams running in stereo `S32_LE`. All clients exited successfully without reporting an xrun. Afterward both interfaces returned to alt 0, both streams stopped, and the ALSA control contents matched their pre-test snapshot. These observations address active interfaces in [ADR-010](../adrs/ADR-010-solo-clock-selection.md); they do not supply individual USB packet lengths, timestamps or accumulated frame counts.

### Stock isochronous packet trace — 2026-12-02

**Result:** on this Solo, stock playback ran with no capture URBs at 44.1, 48 and 96 kHz. In both playback-only and duplex, the measured OUT packet sequence matched a bus-synchronous nominal schedule throughout each selected 8,000-microframe window. At 44.1 kHz that means 3,900 five-frame packets and 4,100 six-frame packets, in a phase-dependent order. This supports a bus-synchronous playback candidate under [ADR-010](../adrs/ADR-010-solo-clock-selection.md); it does not measure an on-wire clock or qualify the Rust driver.

At 08:58:58–08:59:23 CET the high-speed `1235:8211`, revision `0645`, was at port `7-4`, bus/device `007/008`, on `snd_usb_audio` with `lowlatency=Y`. Kernel and ALSA versions were as in the earlier altsetting runs. Each client used the commands above with `-d 4`: four seconds of stereo `S32_LE` silence, adding input to `/dev/null` for duplex. During streaming, interface 1/2 alts were `1/0` for playback and `1/1` for duplex, and both active PCMs reported the requested rate.

| Rate (Hz) | Mode | OUT requested = completed bytes/packet | IN requested → completed bytes/packet | OUT / IN frames per 8,000 packets | Observed OUT / IN descriptors per URB in sample |
| ---: | --- | --- | --- | --- | --- |
| 44,100 | Playback | 40 or 48 | Inactive | 44,100 / — | 42–44 / — |
| 44,100 | Duplex | 40 or 48 | 72 → 40 or 48 | 44,100 / 44,100 | 42–44 / 8 |
| 48,000 | Playback | 48 | Inactive | 48,000 / — | 46–48 / — |
| 48,000 | Duplex | 48 | 72 → 48 | 48,000 / 48,000 | 46–48 / 8 |
| 96,000 | Playback | 96 | Inactive | 96,000 / — | 46–48 / — |
| 96,000 | Duplex | 96 | 144 → 96 | 96,000 / 96,000 | 46–48 / 8 |

**Acquisition and completeness.** The binary [usbmon API](https://docs.kernel.org/usb/usbmon.html) supplied both URB events and the complete ISO descriptor vectors. Only bus 7 was opened, read-only. The unprivileged reader selected the rediscovered device number, isochronous transfer type and endpoints `0x01`/`0x81` before reading descriptor metadata. It did not retain transfer payloads, unrelated events or raw URB addresses. For each of the 32,386 selected events, the number of captured descriptors equaled the URB's declared packet count; monitor drops were zero. All 16,193 submissions paired with completions by endpoint and transient URB identifier before reuse. No capture URBs on `0x81` occurred anywhere in the playback-only runs. The 36 capture completions with `-ECONNRESET` were at the ends of the three duplex runs, outside the samples. No client reported an xrun. Both PCMs closed, both alts returned to zero, controls matched, and the temporarily loaded `usbmon` module was removed after its reader closed.

**Sample and timing.** For each active endpoint start at the first completion at or after the one-second settings snapshot. Retain both events' metadata through the URB containing packet 8,000; count only the first 8,000 packets. The [six trace fixtures](../../crates/audio-core/tests/fixtures/solo-0645-stock-iso/) have one paired URB per row: endpoint, submission/completion timestamps in Unix microseconds, completion `start_frame`, interval, descriptor count and the two ordered byte-length vectors. In each sample all URBs and completed descriptors succeeded, offsets matched their submissions, and `start_frame` advanced by the preceding descriptor count modulo 16,384. Every interval was one high-speed microframe. OUT host completion gaps were 5,245–5,512 µs at 44.1 kHz and 5,745–6,035 µs across the integral rates. IN gaps across the three duplex windows were 986–1,014 µs. These are host observations for grouped URBs, not individual packet timestamps. Stock grouping does not set the candidate's `nr_packs`.

The [offline replay](verification.md#stock-trace-windows--usb-03) checks the prefix counts and production packet admission. The [production clock](verification.md#synchronous-playback-calculator--usb-03-inv-04) reproduces the OUT lengths at each window's fitted phase. The other three supported rates have arithmetic evidence; guest playback-only and duplex qualification remain open.

### Stock analog round-trip latency — 2026-12-02

The right rear line output was patched to input 2 in **Line** mode with Direct Monitor **off**. With both the large MONITOR knob and input 2 gain at midpoint, a direct ALSA check returned a 997 Hz component of 0.02132 full-scale peak at both rates for a right-only −30 dBFS tone. The [earlier low-return run](https://github.com/nodewright/scarlett-rs/issues/69#issuecomment-7345359333) could not establish latency.

| Start (CET) | Rate / graph quantum | Peak offset in frames (occurrences) | Clean round trip | JACK xrun callbacks / frame discontinuities | Host 1-min load, start → end |
| --- | --- | --- | --- | --- | --- |
| 14:42:23 | 48 kHz / 32 | 248 (64) | 5.167 ms | 0 / 0 | 2.33 → 2.23 |
| 14:42:39 | 96 kHz / 32 | 194 (64) | 2.021 ms | 0 / 0 | 2.04 → 1.87 |
| 14:43:09 | 48 kHz / 32 | 265 (64) | 5.521 ms | 0 / 0 | 1.78 → 2.04 |
| 14:43:21 | 96 kHz / 32 | 202 (64) | 2.104 ms | 0 / 0 | 2.04 → 2.10 |
| 14:43:33 | 48 kHz / 32 | 160 (1), 176 (9), 180 (2), 192 (2), 208 (4), 212 (8), 224 (17), 240 (1), 256 (20) | Interrupted | 39 / 25 | 2.02 → 2.09 |
| 14:43:45 | 96 kHz / 32 | 174 (5), 206 (35), 213 (1), 238 (23) | Interrupted | 176 / 280 | 2.01 → 2.08 |

**Graph and method.** Each row started a fresh Solo-only PipeWire 1.6.11 graph on the stock driver (`lowlatency=Y`), on the same host kernel and port as the packet trace. Its private socket and fixed rate avoided changing the desktop graph. ALSA capture drove playback on the same clock, with resampling disabled. Both active PCMs reported stereo `S32_LE`, `MMAP_INTERLEAVED`, period 16 and buffer 16,384 frames, at the row's rate. The JACK client checked its rate and 32-frame callback size throughout; no mismatches occurred. The host exposed 32 logical CPUs; no deliberate stress workload was added.

Each acquisition covered 70 windows of `rate / 8` client frames (8.75 seconds of samples). The first six windows were quiet. In each of the next 64 windows the client emitted one sample at ±0.02 FS on playback FR, alternating sign, and measured the position and signed amplitude of the largest absolute input-2 sample. All 384 returned peaks matched the emitted polarity; across all runs they were 0.01017–0.01246 FS in magnitude versus at most 0.000656 FS in the quiet windows (rounded). A synthetic 17-frame delay checked the detector separately. The [per-window metadata](solo-0645-stock-loopback.csv) lists every peak; the sign correction uses the alternating window sign, including in the quiet controls. The [probe source, graph configuration and acquisition commands](https://github.com/nodewright/scarlett-rs/issues/69#issuecomment-7347388375) permit a repeat. No audio was saved.

Dividing peak offset by the **effective** rate gives client-to-client physical round-trip time in a continuous run, including graph, stock driver and analog conversion. An interrupted frame stream cannot support that conversion reliably. Two starts per profile were clean; the third at each rate was not. Even the clean 48 kHz results straddled 5.5 ms across starts. These are stock comparison data, not a loaded 60-minute test, application latency or candidate qualification. After the runs both PCMs were closed, streaming interfaces were at alt 0, `snd_usb_audio` was bound and the mixer and desktop graph settings matched preflight.

### Next bench session

1. Use the [stock packet trace](#stock-isochronous-packet-trace--2026-12-02) as the reference when qualifying candidate playback alone and in duplex in the guest.
2. After guest qualification, compare the candidate with the [stock analog baseline](#stock-analog-round-trip-latency--2026-12-02) using the same port, graph, levels and physical path. Record every start, including interrupted runs, and restore prior routing and controls afterward.
3. Inventory vendor operations using public references and observed behavior. Separate “readable”, “writable”, “persistent”, and “unknown”; leave undocumented capabilities unadvertised until verified. Skip persistent writes during discovery.
4. Reserve the guest exclusively for the Solo when testing the new driver. Exercise disconnect, teardown and rebind there before any host trial. No physical stream, passthrough, unbind, persistent write or benchmark was part of the planning inspection.

### Upstream Scarlett tools and the stock comparison

Geoffrey Bennett’s Scarlett mixer support is part of the stock Linux USB audio stack (see [the kernel source][mixer]). The three companion repositories serve different purposes:

| Reference | What we can learn for the Solo 3rd Gen |
| --- | --- |
| [`alsa-scarlett-gui`: Solo/2i2 controls](https://github.com/geoffreybennett/alsa-scarlett-gui/blob/092a3a009c2f5b43c902457be5222d47a51cf5e4/docs/iface-small.md) | Compare control names, choices and front-panel behavior. The [Gen 3 Solo demo state](https://github.com/geoffreybennett/alsa-scarlett-gui/blob/092a3a009c2f5b43c902457be5222d47a51cf5e4/demo/Scarlett%20Gen%203%20Solo.state#L886-L995) contains more than one card. Its `state.USB_1` block matches our stock observations: firmware `1605`, input **2** Line/Inst and a boolean Direct Monitor. The first block describes a different control set. Select by device identity; neither a demo card name nor its saved values establish live state. |
| [`scarlett2`: firmware management CLI](https://github.com/geoffreybennett/scarlett2/blob/c8eba1425e7162fb76ce3df42090b6b10482cae1/README.md) | Its Solo example distinguishes the running firmware version from versions available for USB product `8211`. Useful vocabulary for diagnostics. Audio streaming and Ardour routing are outside this tool’s job. |
| [`scarlett2-firmware`: image catalog](https://github.com/geoffreybennett/scarlett2-firmware/tree/a81d62812903cddde15f6d84d07152802cab10b2/firmware) | The `1235-8211-1605` entry agrees with the ID and version reported on our bench. That is a version cross-check, not a byte comparison with the installed firmware. The images have [Focusrite’s license](https://github.com/geoffreybennett/scarlett2-firmware/blob/a81d62812903cddde15f6d84d07152802cab10b2/LICENSE.Focusrite); [ADR-003](../adrs/ADR-003-stock-firmware.md) keeps the existing firmware for the driver comparison. |

Use the GUI as the reference for operating the Solo’s controls, and `snd-usb-audio` as the reference for streaming. For the musician workflow, compare whether a switch gives Ardour an isolated Ch 2 DI, preserves tone and levels, and restores the starting controls on failure. For performance, compare ordered duplex, xruns across fresh starts, and [physical round-trip latency](#stock-analog-round-trip-latency--2026-12-02). Replay the same saved dry take through NAM at 48 kHz / 128 frames on both drivers; measure processed monitoring separately from dry loopback ([VER-05](../specs/SPEC-004-verification-and-release.md)). A control-panel feature list gives no latency or reliability result.

#### Firmware in Focusrite’s desktop release — 2026-12-08

The [official Solo download](https://downloads.focusrite.com/focusrite/scarlett-3rd-gen/scarlett-solo-3rd-gen) served a macOS Control 2 disk image with SHA-256 `ee1db295eb8d1ba9efb0601e09e4900909f7e64f8cdd6c61359491f5a8c90a21`. Its `Info.plist` gives app version **1.1232.0.0**. Both architectures of the host application contain a byte-for-byte copy of the complete **1605** firmware payload for USB `1235:8211`.

To reproduce the comparison, use the [catalog file](https://github.com/geoffreybennett/scarlett2-firmware/blob/a81d62812903cddde15f6d84d07152802cab10b2/firmware/scarlett2-1235-8211-1605.bin) and its [52-byte header layout](https://github.com/geoffreybennett/scarlett2/blob/c8eba1425e7162fb76ce3df42090b6b10482cae1/scarlett2-firmware.h). The header identifies the model and version and gives the payload length (107,008 bytes) and SHA-256 (`8c879ec2978ead20eaec63debac1fcb6e62468c14c96d39df0b3fc149036c1a5`). That digest matches the payload after the header and the same-length ranges at file offsets 71,190,752 (x86-64) and 160,454,045 (arm64) in `Focusrite Control 2.app/Contents/MacOS/Focusrite Control 2`. The Solo’s last stock readback matches the **version** bundled in this release. No flash contents were read and no connected-device updater check was run.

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

### Stock PipeWire RT, loopback and 64-frame soak — 2026-12-10

Workstation host measurements on stock `snd_usb_audio` (`7.3.8-201.nobara.fc44.x86_64`, cmdline `preempt=full threadirqs iommu=pt usbcore.autosuspend=-1`, PipeWire `1.6.11` with CCX 3 `data-loop.proaudio` on CPUs `12-15`, IRQ ban `12-15,28-31`, and Scarlett Solo isolated on CPU-direct xHCI `0000:2f:00.3` Bus `007`). These observations provide workstation stock context for [#80](https://github.com/nodewright/scarlett-rs/issues/80); they do not replace the candidate driver qualification or the 60-minute candidate duplex release gate.

- **RT wake jitter (`cyclictest -t 1 -p 95 -a 12 -m -i 200 -l 10000`):** `Min: 2 µs`, `Avg: 3 µs`, `Max: 20 µs`.
- **Physical `jack_iodelay` analog loopback (`48,000 Hz`, Direct Monitor off, patch playback to Ch 2):**
  - `128` frames: **`877.846` frames (`18.288 ms` total RTL)**, `new playback/capture latency: [192, 192]`, `extra loopback latency: 493 frames` (`-I/-O 246`), `pro-output-0 ERR=5`.
  - `64` frames: **`499.846` frames (`10.413 ms` total RTL)**, `new playback/capture latency: [128, 128]`, `extra loopback latency: 243 frames` (`-I/-O 121`), `pro-output-0 ERR=5 -> 5` (`0` new xruns).
- **Loaded `48 kHz / 64`-frame PipeWire soak (`2026-12-10T07:44:11+01:00` → `08:32:13+01:00`, `48m 02s`, `720` `pw-top` samples):**

| PipeWire node | Samples (`n`) | `ERR` start → end (`delta`) | `WAIT` med / max (µs) | `BUSY` med / max (µs) | `B/Q` med / p95 / max | Notes |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `alsa_output...pro-output-0` | 720 | `8 → 8` (`0`) | 128.9 / 388.5 | 3.3 / 29.2 | 0.00 / 0.00 / 0.02 | All 720 samples at `64 / 48000` |
| `alsa_input...pro-input-0` | 720 | `2 → 2` (`0`) | 6.4 / 33.3 | 1.5 / 18.2 | 0.00 / 0.00 / 0.01 | Active capture node |
| `Soak64.0/x42 Instrument Tuner` | 720 | `0 → 0` (`0`) | 14.8 / 102.7 | 48.0 / 140.3 | 0.04 / 0.06 / 0.11 | Headless CCX 3 plugin |
| `Soak64.0/LSP Gate Mono` | 720 | `0 → 0` (`0`) | 15.2 / 63.2 | 4.6 / 47.9 | 0.00 / 0.01 / 0.04 | Headless CCX 3 plugin |
| `Soak64.0/Neural Amp Modeler` | 720 | `0 → 0` (`0`) | 18.0 / 66.1 | 103.9 / 317.6 | 0.08 / 0.14 / 0.24 | Headless CCX 3 plugin |
| `Soak64.0/LSP Impulse Responses Mono` | 720 | `0 → 0` (`0`) | 17.6 / 71.2 | 4.6 / 173.0 | 0.00 / 0.02 / 0.13 | Headless CCX 3 plugin |

Combined 4-plugin DSP load (`B/Q` against the `1.333 ms` 64-frame quantum) measured **min `0.10`**, **median `0.12`**, **p95 `0.21`**, **mean `0.131`**, and **max `0.40`** with **0 delta xruns** on Scarlett ALSA nodes and all 4 real-time plugins. The un-pinned non-RT `pw-cat` `/dev/zero` feeder stream used to keep the graph active logged `ERR 0 → 3874`.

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
