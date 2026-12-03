# Instrumented guest boot

`just test-vm` (also `task test-vm`) builds upstream Linux for x86-64, boots it under KVM, checks the **running** guest, then powers it down. This is the no-device stage of [ADR-009](../../docs/adrs/ADR-009-guest-first.md). It uses direct QEMU with a small initramfs, no host-root export, no guest disk or NIC and one virtual xHCI controller. It does not need access to the Solo.

## Reproduce on the bench

Use the repository's Go and Task versions and `just` 1.59.0. The qualified guest build used these signed Fedora 44 packages: `rust`, `rust-src` and `rust-std-static` **1.99.1-2.fc44**, `clang`, `clang-libs`, `llvm`, `llvm-libs`, `lld` and `lld-libs` **22.1.8-4.fc44**, `bindgen-cli` **0.72.1-4.fc44**, `qemu-system-x86-core` and `qemu-common` **10.2.2-1.fc44**, `seabios-bin` **1.17.0-10.fc44**. Use the normal x86 kernel build prerequisites (including make, flex, bison, ELF headers, bc, xz and gzip). Keep these compilers on the **guest build command's** `PATH`: product Rust is separately pinned. The guest kernel's `CONFIG_RUST && CONFIG_KASAN` requires Clang. Rust reported LLVM 22.1.8; bindgen used the matching libclang.

From the Scarlett-RS checkout:

```sh
mkdir -p target/guest
git clone --depth 1 --branch v7.3 https://github.com/torvalds/linux.git target/guest/linux
just test-vm
```

An existing clean source checkout may be selected with `GUEST_SOURCE`. The build verifies the exact commit, expands [guest_defconfig](guest_defconfig) with `olddefconfig`, checks the full config digest and builds both `bzImage` and modules. It checks the Rust kernel metadata, stock USB audio module and USB/ALSA exports. The [pins](profile.env) include the expected guest release, config, BIOS and boot ROM. The QEMU data directory defaults to `/usr/share/qemu` and the BIOS to `/usr/share/seabios/bios-256k.bin`; for user-local packages set `QEMU_DATA_DIR` and `GUEST_BIOS` explicitly. The QEMU data directory must contain the matching `linuxboot_dma.bin`. `GUEST_BUILD_JOBS` defaults to 6. Run unprivileged with `/dev/kvm` access.

The initramfs uses the static `/usr/bin/busybox` from the signed Fedora 44 `busybox-1:1.37.0-7.fc44.x86_64` package. Set `GUEST_BUSYBOX` to the extracted binary if using user-local packages. The build checks its SHA-256 before including it. The [archive manifest](initramfs.list) includes the in-tree `snd-usb-audio` module and its five modular dependencies from **this** kernel build.

Each invocation saves the effective `kernel.config`, artifact hashes, initramfs and serial log in a new `target/guest/run.*` directory. [Guest PID 1](../../tools/quality/cmd/guest-init/main.go) requires the pinned release and exact decompressed config, generic KASAN, lockdep, kmemleak, Rust, the live kmemleak file and one bound xHCI device with only its two root hubs. Starting with an empty `/proc/modules` and no stock USB audio driver registered, it runs `depmod -a` and `modprobe snd-usb-audio` in the guest. The USB driver's sysfs `module` link must resolve to `snd_usb_audio`. After `modprobe -r`, the driver must be absent, `/proc/modules` empty again and kernel taint zero. The host requires both `SCARLETT_STOCK_MODULE_ROUNDTRIP_OK` and `SCARLETT_NO_DEVICE_BOOT_OK` plus the power-down message.

Before stock load and after unload, PID 1 checks that all eight ports of the pinned xHCI controller (four USB 2, four USB 3) are powered and disconnected. It reads the live [PORTSC register](https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/drivers/usb/host/xhci-debugfs.c#L327-L335) of each port. A connected device can already be enumerating before its `idVendor` is visible in sysfs. The current connection bit, not the change bit, determines whether a device is present. These two observations do not monitor intervening hotplug.

After stock unload, PID 1 waits six seconds and requests two [kmemleak scans](https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/mm/kmemleak.c). This kernel requires a five-second minimum object age, and a first scan can establish an object's checksum without reporting it. Both scan writes must succeed and the report must read as empty before PID 1 prints either success marker. It does not clear reports or print their contents. An empty report is an observation after this module round trip; reachable allocations and leaks outside kmemleak's detection remain possible.

Before stock load and again after the leak scans, PID 1 reads `/proc/sys/kernel/prove_locking` and the `debug_locks:` field in `/proc/lockdep_stats`. Both must be 1. In the [pinned lock acquisition path](https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/kernel/locking/lockdep.c#L5136-L5150), disabled debug locks bypass bookkeeping, while disabled dependency checking skips validation even with debug locks enabled. These reads check runtime state at the two observations. They neither change the settings nor establish that a workload exercised every locking path.

`just test-vm` also boots the same kernel and initramfs with a simulated full-speed hub on virtual connector 1. This negative control must report `port05: connected xHCI port` before stock load. A third boot leaves the bus empty and passes `lockdep.prove_locking=0`; PID 1 must reject disabled dependency checking before stock load. Both controls must emit neither success marker and power down. Their serial output is saved in `connected-hub.log` and `lockdep-disabled.log` beside the clean boot's `serial.log`. None of the boots use host USB.

This boot validates the kernel/tools and virtual controller. It neither loads a Scarlett-RS module nor exercises a physical URB, VMA, suspend or detach. Solo-only passthrough and subsequent stock reclaim remain part of [#70](https://github.com/EpicBlackWolfZ/Scarlett-RS/issues/70). The hardware runner is separate from ordinary hosted verification; the guest's Go tests and launcher lint run in `task verify`.

### Observe stock state on the host

Run `SOLO_PORT=7-4 task check-stock-solo` with the Solo's actual physical port (a port behind a hub can look like `7-4.1`). The check reads only the named port and its associated ALSA card. It requires `1235:8211` at 480 Mbit/s, configuration 1, all three audio interfaces bound to `snd-usb-audio`, streaming interfaces 1 and 2 at alt 0, and every capture and playback substream closed. An open PCM can keep alt 0 until streaming starts. The output names the port and card, not PCM clients.

Before reading the PCM statuses and again afterwards, the observer checks `busnum`, `devnum` and `devpath` on the pinned USB device. The bus and physical route must match the named port. The pinned ALSA card's [`usbbus`](https://github.com/torvalds/linux/blob/c03c1a14507dfaf8b856c2608f9ac216021fc222/sound/usb/proc.c#L33-L39) must report the same bus and device address at both observations. On shutdown the stock driver returns no address, which fails the check. The success line includes the address from these checks (for example `USB 007/008`), so no separate lookup is needed.

The observer also checks device identity, speed, configuration, all three driver links and both streaming altsettings on either side of the PCM reads. It pins the registered `snd-usb-audio` directory for these comparisons. At the end, the control interface must still name just the original card, and its card directory and `/sys/class/sound/cardN` must still resolve to the pinned card. A stable USB address alone does not detect an interface unbind or a switch to an active altsetting.

Use the same check before handoff and after stock rebind; the USB device address and card number may both change between runs. These are sequential observations: a change that is reversed between reads can be missed. A pass cannot reserve the port, authorize opening its current device node, or establish that a previous guest session used this attachment. Physical qualification also requires scoped passthrough and successful stock duplex after reclaim.
