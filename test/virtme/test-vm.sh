#!/usr/bin/env bash
set -euo pipefail
umask 077
source test/virtme/profile.env

if (( $# > 1 )) || { (( $# == 1 )) && [[ $1 != stock-audio && $1 != stock-hotplug ]]; }; then
    echo "usage: test-vm.sh [stock-audio|stock-hotplug]" >&2
    exit 2
fi

root=$PWD
out=$root/target/guest
build=$out/build
src=$(realpath "${GUEST_SOURCE:-$out/linux}")
qemu_data=$(realpath "${QEMU_DATA_DIR:-/usr/share/qemu}")
bios=$(realpath "${GUEST_BIOS:-/usr/share/seabios/bios-256k.bin}")
GUEST_BUSYBOX=$(realpath "${GUEST_BUSYBOX:-/usr/bin/busybox}")
export GUEST_BUSYBOX GUEST_BUILD="$build"
test "$(id -u)" != 0
test -r /dev/kvm
test -w /dev/kvm
test "$(git -C "$src" rev-parse HEAD)" = "$KERNEL_COMMIT"
test -z "$(git -C "$src" status --porcelain)"
qemu-system-x86_64 --version | grep -Fx 'QEMU emulator version 10.2.2 (qemu-10.2.2-1.fc44)'
printf '%s  %s\n' "$BIOS_SHA256" "$bios" "$BOOT_ROM_SHA256" "$qemu_data/linuxboot_dma.bin" | sha256sum -c -
printf '%s  %s\n' "$BUSYBOX_SHA256" "$GUEST_BUSYBOX" | sha256sum -c -

export KBUILD_BUILD_TIMESTAMP='2026-12-02 00:00:00 +0000'
export KBUILD_BUILD_HOST=guest KBUILD_BUILD_USER=scarlett KBUILD_BUILD_VERSION=1
kmake=(make -s -C "$src" O="$build" ARCH=x86_64 LLVM=1)
mkdir -p "$build"
"${kmake[@]}" rustavailable
cp test/virtme/guest_defconfig "$build/.config"
"${kmake[@]}" olddefconfig
printf '%s  %s\n' "$CONFIG_SHA256" "$build/.config" | sha256sum -c -
"${kmake[@]}" -j"${GUEST_BUILD_JOBS:-6}" bzImage modules
test -s "$build/rust/libkernel.rmeta"
test -s "$build/sound/usb/snd-usb-audio.ko"
for symbol in usb_alloc_urb usb_submit_urb usb_kill_urb snd_card_new snd_pcm_new snd_pcm_period_elapsed; do
    grep -F $'\t'"$symbol"$'\t' "$build/Module.symvers"
done

run=$(mktemp -d "$out/run.XXXXXX")
echo "Guest evidence: $run"
cp "$build/.config" "$run/kernel.config"
CGO_ENABLED=0 GOOS=linux GOARCH=amd64 go -C tools/quality build -trimpath -buildvcs=false \
    -ldflags "-X main.expectedConfig=$CONFIG_SHA256 -X main.expectedRelease=$KERNEL_RELEASE" \
    -o "$run/init" ./cmd/guest-init
cd "$run"
cp "$root/test/virtme/initramfs.list" initramfs.list
printf 'slink /lib/modules/%s /modules 0777 0 0\n' "$KERNEL_RELEASE" >>initramfs.list
"$build/usr/gen_init_cpio" -t 0 initramfs.list | gzip -n >initramfs.cpio.gz
sha256sum kernel.config "$build/arch/x86/boot/bzImage" initramfs.cpio.gz >hashes
boot() {
    local extra_cmdline=$1
    shift
    timeout 90 qemu-system-x86_64 -no-user-config -nodefaults -machine pc-q35-10.2,accel=kvm \
        -cpu qemu64 -m 2048 -smp 2 -display none -monitor none -serial stdio -nic none -no-reboot \
        -device qemu-xhci,id=xhci,p2=4,p3=4 -L "$qemu_data" -bios "$bios" \
        -kernel "$build/arch/x86/boot/bzImage" -initrd "$PWD/initramfs.cpio.gz" \
        -append "console=ttyS0,115200 rdinit=/init panic_on_warn=1 oops=panic panic=1 loglevel=7${extra_cmdline:+ $extra_cmdline}" "$@"
}
if [[ ${1:-} == stock-hotplug ]]; then
    go -C "$root/tools/quality" build -trimpath -buildvcs=false -o "$run/guest-hotplug" ./cmd/guest-hotplug
    for port in 1 2; do
        socket="control-$port.sock"
        boot '-- stock-hotplug' -audiodev none,id=silent -qmp "unix:$socket,server=on,wait=off" 2>&1 |
            tee "hotplug-$port.log" | ./guest-hotplug "$socket" "$port"
        tr -d '\r' <"hotplug-$port.log" | grep -E '^SCARLETT_|^guest check:|^reboot: Power down$'
    done
    exit 0
fi
if [[ ${1:-} == stock-audio ]]; then
    audio=(-audiodev 'none,id=silent' -device 'usb-audio,bus=xhci.0,port=1,multi=off,audiodev=silent')
    boot '-- stock-audio' "${audio[@]}" >virtual-stock.log 2>&1
    tr -d '\r' <virtual-stock.log | grep '^SCARLETT_' >virtual-stock.markers
    diff -u - virtual-stock.markers <<'EOF'
SCARLETT_STOCK_LOAD cycle=1
SCARLETT_STOCK_CYCLE cycle=1 bound=2 released=2 modules=0
SCARLETT_STOCK_LOAD cycle=2
SCARLETT_STOCK_CYCLE cycle=2 bound=2 released=2 modules=0
SCARLETT_VIRTUAL_STOCK_AUDIO_OK
EOF
    cat virtual-stock.markers
    if grep -Eq '^guest check:|Kernel panic|BUG:|WARNING:' virtual-stock.log; then
        echo "unexpected guest outcome in virtual-stock.log" >&2
        exit 1
    fi
    grep -F 'reboot: Power down' virtual-stock.log

    boot '-- stock-audio' "${audio[@]}" -device usb-hub,bus=xhci.0,port=2 >extra-port.log 2>&1
    tr -d '\r' <extra-port.log | grep -Fx 'guest check: port06: connected xHCI port'
    if grep -Eq 'SCARLETT_|Kernel panic|BUG:|WARNING:' extra-port.log; then
        echo "unexpected guest outcome in extra-port.log" >&2
        exit 1
    fi
    grep -F 'reboot: Power down' extra-port.log
    exit 0
fi
boot '' >serial.log 2>&1
if ! tr -d '\r' <serial.log | grep -Fx 'SCARLETT_STOCK_MODULE_ROUNDTRIP_OK'; then
    echo "guest did not demonstrate stock USB audio registration and removal" >&2
    exit 1
fi
tr -d '\r' <serial.log | grep -Fx 'SCARLETT_NO_DEVICE_BOOT_OK'
grep -F 'reboot: Power down' serial.log

# Same guest, no physical USB. The full-speed hub on connector 1 is on the
# first USB 2 port (PORTSC 5), after four USB 3 ports on this virtual xHCI.
boot '' -device usb-hub,bus=xhci.0,port=1 >connected-hub.log 2>&1
tr -d '\r' <connected-hub.log | grep -Fx 'guest check: port05: connected xHCI port'
if grep -Eq 'SCARLETT_(NO_DEVICE_BOOT_OK|STOCK_MODULE_ROUNDTRIP_OK)' connected-hub.log; then
    echo "guest accepted a bus with an attached hub" >&2
    exit 1
fi
grep -F 'reboot: Power down' connected-hub.log

# Exercise the PID 1 precondition with the same config and an empty bus.
boot 'lockdep.prove_locking=0' >lockdep-disabled.log 2>&1
tr -d '\r' <lockdep-disabled.log | grep -Fx 'guest check: before stock load: expected prove_locking to be 1'
if grep -Eq 'SCARLETT_(NO_DEVICE_BOOT_OK|STOCK_MODULE_ROUNDTRIP_OK)' lockdep-disabled.log; then
    echo "guest accepted disabled dependency checking" >&2
    exit 1
fi
grep -F 'reboot: Power down' lockdep-disabled.log
