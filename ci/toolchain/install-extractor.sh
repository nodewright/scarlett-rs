#!/usr/bin/env bash
# Sourced by install.sh, which provides the verified fetch and temporary directory.
install_extractor() (
    set -euo pipefail
    : "${temp:?install.sh must provide a temporary directory}"
    export LC_ALL=C
    extraction="$QUALITY_BIN/models/aeneas"
    lean="lean-$EXTRACTION_LEAN_VERSION-linux"
    mkdir -p "$extraction/lib" "$extraction/lean/bin" "$extraction/lean/lib"
    rustup toolchain install "$CHARON_RUST_TOOLCHAIN" --profile minimal --no-self-update
    fetch "https://github.com/AeneasVerif/aeneas/releases/download/$AENEAS_VERSION/aeneas-linux-x86_64.tar.gz" 13a645e127e8db6975e0c8a5857880c2c9d344d350207724a4fba37f2f491d2a
    tar -xf "$temp/download" -C "$temp"
    install -m755 "$temp"/{aeneas,charon,charon-driver} "$extraction"
    fetch "https://github.com/leanprover/lean4/releases/download/v$EXTRACTION_LEAN_VERSION/$lean.tar.zst" 2b7ab1ed8b92d2e6abfaf41344823b510064dbc9c0260cac73eb496ab2dea6eb
    tar -xf "$temp/download" -C "$temp"
    export PATH="$temp/$lean/bin:$PATH"
    export MATHLIB_NO_CACHE_ON_UPDATE=1 MATHLIB_CACHE_DIR="$temp/mathlib-cache"
    cd "$temp/backends/lean"
    # Lake uses the Git revisions in Aeneas's release manifest. Download only
    # the imported dependency closure and verify all cache blobs before unpacking.
    grep -hEr '^(public |meta |private )*import (Mathlib|Batteries|Qq|Aesop|LeanSearchClient|Plausible|ImportGraph|ProofWidgets)\.' \
        Aeneas AeneasMeta Aeneas.lean AeneasMeta.lean |
        sed -E 's/^.*import ([[:alnum:]_.]+).*$/\1/' | sort -u > "$temp/imports"
    xargs lake exe cache get- < "$temp/imports"
    (cd "$MATHLIB_CACHE_DIR" && sha256sum -- *.ltar) | sha256sum > "$temp/cache-digest"
    test "$(cut -d' ' -f1 "$temp/cache-digest")" = a56d421d0ebde5d19da74a1b05d3a2c3a1254eeb8da7b4fc7e1fe3482915beba
    lake exe cache unpack

    # The verification job only elaborates Lean files. Install the compiled
    # libraries, not Lake's checkouts, build trees, native compiler or cache.
    for lib in .lake/packages/*/.lake/build/lib/lean .lake/build/lib/lean; do
        cp -a "$lib/." "$extraction/lib/"
    done
    install -m755 "$temp/$lean/bin/lean" "$extraction/lean/bin"
    tar -C "$temp/$lean/lib" --exclude='*.a' -cf - lean |
        tar -C "$extraction/lean/lib" -xf -
    # Upstream .olean files can be mode 0600; verify runs as the caller's UID.
    chmod -R a+rX "$extraction"
)
