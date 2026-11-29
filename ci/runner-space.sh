#!/usr/bin/env bash
set -euo pipefail

# Only the disposable hosted Ubuntu VM owns these preinstalled SDK packages.
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted && ${RUNNER_OS:-} == Linux ]]
case "${1:-}" in
    publish) gib=26 ;; # unpack extraction inputs, assemble the image and export its layers
    verify)  gib=16 ;; # pull/unpack the 11.3 GB image and run the gate
    *) exit 2 ;;
esac
store=$(docker info --format '{{.DockerRootDir}}')
available() { df -Pk "$store" | awk 'NR == 2 {print $4}'; }
minimum=$((gib * 1024 * 1024))
before=$(available)
printf 'Docker store %s: %s KiB free; require %s GiB for %s\n' "$store" "$before" "$gib" "$1"
if (( before >= minimum )); then exit 0; fi

sdk=/usr/local/lib/android/sdk
manager="$sdk/cmdline-tools/latest/bin/sdkmanager"
packages=$(mktemp)
trap 'rm -f "$packages"' EXIT
# Use the SDK's own package database. Neither Linux verification nor image
# publication uses the hosted runner's Android NDKs or Android target platforms.
"$manager" --sdk_root="$sdk" --list_installed |
    sed -nE 's/^[[:space:]]*((ndk|platforms);[^ |]+)[[:space:]]*\|.*/\1/p' > "$packages"
if [[ -s $packages ]]; then
    cat "$packages"
    "$manager" --sdk_root="$sdk" --uninstall --package_file="$packages"
fi
after=$(available)
printf 'Docker store after releasing Android packages: %s KiB free\n' "$after"
if (( after < minimum )); then
    echo "Insufficient space for $1; stopping before registry access" >&2
    exit 1
fi
