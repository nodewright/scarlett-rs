#!/usr/bin/env bash
set -euo pipefail
umask 077
export LC_ALL=C
source test/virtme/profile.env

repo=$PWD
out=$repo/target/guest
build=$out/build
src=$(realpath "${GUEST_SOURCE:-$out/linux}")
test "$(git -C "$src" rev-parse HEAD)" = "$KERNEL_COMMIT"
test -z "$(git -C "$src" status --porcelain)"
printf '%s  %s\n' "$CONFIG_SHA256" "$build/.config" | sha256sum -c -
grep -Fx "$KERNEL_RELEASE" "$build/include/config/kernel.release"
test -s "$build/rust/libkernel.rmeta"
run=$(mktemp -d "$out/policy.XXXXXX")
echo "Kernel policy evidence: $run"

build_policy() {
    local dir=$1
    make -s -C "$src" O="$build" ARCH=x86_64 LLVM=1 M="$repo/driver/snd-scarlett-rs" \
        MO="$dir" SCARLETT_REPO="$repo" KRUSTFLAGS=-Dwarnings CONFIG_OBJTOOL_WERROR=y scarlett_policy.o
}

for dir in "$run/first" "$run/second"; do
    mkdir "$dir"
    build_policy "$dir"
    for crate in audio_proto audio_core; do
        test -s "$dir/$crate.o"
        test -s "$dir/lib$crate.rmeta"
        llvm-nm --extern-only --defined-only --just-symbol-name "$dir/$crate.o" >"$dir/$crate.symbols"
        test -s "$dir/$crate.symbols"
    done
    sort -u "$dir/audio_proto.symbols" "$dir/audio_core.symbols" >"$dir/expected.symbols"
    llvm-nm --extern-only --defined-only --just-symbol-name "$dir/scarlett_policy.o" | sort -u >"$dir/linked.symbols"
    comm -23 "$dir/expected.symbols" "$dir/linked.symbols" >"$dir/missing.symbols"
    if [[ -s "$dir/missing.symbols" ]]; then
        echo "Kernel policy link lost crate definitions: $dir/missing.symbols" >&2
        exit 1
    fi
done
cmp "$run/first/scarlett_policy.o" "$run/second/scarlett_policy.o"

for crate in audio_core audio_proto; do
    metadata="lib$crate.rmeta"
    rm "$run/first/$metadata"
    build_policy "$run/first"
    if [[ ! -s "$run/first/$metadata" ]]; then
        echo "Incremental Kbuild did not regenerate $metadata" >&2
        exit 1
    fi
    cmp "$run/first/$metadata" "$run/second/$metadata"
    cmp "$run/first/scarlett_policy.o" "$run/second/scarlett_policy.o"
done
sha256sum "$run/first/scarlett_policy.o"
