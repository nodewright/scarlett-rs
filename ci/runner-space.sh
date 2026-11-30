#!/usr/bin/env bash
set -euo pipefail

# Only the disposable hosted Ubuntu VM owns these preinstalled SDK packages.
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted && ${RUNNER_OS:-} == Linux ]]
case "${1:-}" in
    publish) gib=32 ;; # build and export; Creusot adds a Rust compiler and an OCaml switch
    verify)  gib=20 ;; # pull and unpack the image, then run the gate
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
# Use the SDK's own package database. The Linux gate needs no Android targets,
# native toolchains, build tools, Android CMake installations or offline
# Android/Google support repositories.
"$manager" --sdk_root="$sdk" --list_installed |
    sed -nE 's/^[[:space:]]*((ndk|platforms|build-tools|cmake);[^ |]+|extras;(android|google);m2repository)[[:space:]]*\|.*/\1/p' > "$packages"
if [[ -s $packages ]]; then
    cat "$packages"
    "$manager" --sdk_root="$sdk" --uninstall --package_file="$packages"
fi
after=$(available)
printf 'Docker store after releasing Android packages: %s KiB free\n' "$after"
# A publication needs room for both source archives and finished OCI layers.
# Evict only the runner image's completed, versioned CodeQL cache entries.
if [[ $1 == publish ]] && (( after < minimum )); then
    for bundle in /opt/hostedtoolcache/CodeQL/*/x64; do
        [[ $bundle =~ /CodeQL/[0-9]+\.[0-9]+\.[0-9]+/x64$ ]] || continue
        [[ -f $bundle/pinned-version && -f $bundle.complete ]] || continue
        printf 'Evicting unused hosted toolcache bundle: %s\n' "$bundle"
        sudo -n rm -r --one-file-system -- "$bundle" "$bundle.complete"
    done
    after=$(available)
    printf 'Docker store after releasing CodeQL cache: %s KiB free\n' "$after"
fi
if [[ $1 == publish ]] && (( after < minimum )); then
    # Keep the runner's .NET host and runtimes. Only the versioned MSBuild
    # SDKs are expendable; release just enough of them to reach the budget.
    for sdk_version in /usr/share/dotnet/sdk/*; do
        [[ $sdk_version =~ /sdk/[0-9]+\.[0-9]+\.[0-9]+$ && -f $sdk_version/MSBuild.dll ]] || continue
        printf 'Releasing unused build SDK: %s\n' "$sdk_version"
        sudo -n rm -r --one-file-system -- "$sdk_version"
        after=$(available)
        if (( after >= minimum )); then break; fi
    done
    printf 'Docker store after releasing build SDKs: %s KiB free\n' "$after"
fi
if [[ $1 == publish ]] && (( after < minimum )); then
    # Use GHCup itself to remove installed compiler versions on this hosted VM.
    ghcup=/usr/local/.ghcup
    for compiler in "$ghcup"/ghc/*; do
        version=${compiler##*/}
        [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && -x $compiler/bin/ghc ]] || continue
        GHCUP_INSTALL_BASE_PREFIX=/usr/local "$ghcup/bin/ghcup" --offline rm ghc "$version"
        after=$(available)
        if (( after >= minimum )); then break; fi
    done
    printf 'Docker store after releasing Haskell compilers: %s KiB free\n' "$after"
fi
if (( after < minimum )); then
    echo "Insufficient space for $1; stopping before registry access" >&2
    exit 1
fi
