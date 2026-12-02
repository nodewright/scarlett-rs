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

Each invocation saves the effective `kernel.config`, artifact hashes, initramfs and serial log in a new `target/guest/run.*` directory. [Guest PID 1](../../tools/quality/cmd/guest-init/main.go) requires the pinned release and exact decompressed config, generic KASAN, lockdep, kmemleak, Rust, modular ALSA/stock USB audio, the live kmemleak file, one bound xHCI device with only its two root hubs, and zero kernel taint. The host requires the pass marker and power-down message; an early exit, panic or timeout cannot pass without both.

This boot validates the kernel/tools and virtual controller. It neither loads a Scarlett-RS module nor exercises a physical URB, VMA, suspend or detach. Solo-only passthrough and subsequent stock reclaim remain part of [#70](https://github.com/EpicBlackWolfZ/Scarlett-RS/issues/70). The hardware runner is separate from ordinary hosted verification; the config validator's Go tests and launcher lint run in `task verify`.
