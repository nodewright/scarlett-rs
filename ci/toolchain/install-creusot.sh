#!/usr/bin/env bash
# Sourced by install.sh; fetch validates archives before extraction.
install_creusot() (
    set -euo pipefail
    : "${temp:?install.sh must provide scratch space}"
    mkdir -p "$QUALITY_BIN/models"
    # Why3 records its install prefix. Build each complete switch in place;
    # atomically select it only after all compilers and solvers are present.
    local generation
    generation=$(mktemp -d "$QUALITY_BIN/models/creusot-$CREUSOT_VERSION.XXXXXX")
    export CREUSOT_DATA_HOME="$generation"
    trap 'rm -rf -- "$generation"' EXIT
    export CARGO_TARGET_DIR="$temp/target" CARGO_HOME="$temp/cargo"
    export XDG_CONFIG_HOME="$temp/config" XDG_CACHE_HOME="$temp/cache"
    export OPAMROOT="$temp/opamroot" OPAMNODEPEXTS=true
    mkdir -p "$temp"/{src,registry,bin} "$CREUSOT_DATA_HOME/bin"
    export PATH="$temp/bin:$PATH"
    fetch https://github.com/ocaml/opam/releases/download/2.6.1/opam-2.6.1-x86_64-linux b533d393a6967150d6ef41cb3d71e147e93ecbabeb59e921aa412c0ae79ebe3d
    install -m755 "$temp/download" "$temp/bin/opam"
    fetch https://codeload.github.com/ocaml/opam-repository/tar.gz/884e666f91a4e452ae71c9f7512ca7681928366d e8527f92187a2a7cae05669bd6a8ce3dcf8065b45720fea922306c57afba1c3b
    tar -xf "$temp/download" -C "$temp/registry" --strip-components=1
    fetch https://codeload.github.com/creusot-rs/creusot/tar.gz/fd4d85b2c237ef93147e99f6a0c04acfc89a6a17 bc57486e87231e87daec0b0f450487c10ce23ee688a421b4951303e7af27c54e
    tar -xf "$temp/download" -C "$temp/src" --strip-components=1
    cd "$temp/src"
    grep -Fqx "channel = \"$CREUSOT_RUST_TOOLCHAIN\"" rust-toolchain
    grep -Fqx "version = \"$CREUSOT_VERSION\"" Cargo.toml
    # Inside the unprivileged OCI build an additional bubblewrap namespace
    # is unavailable. Native installations use opam's normal sandbox.
    local init_args=()
    if [[ $1 == image-creusot ]]; then init_args+=(--disable-sandboxing); fi
    opam init --bare --no-setup -y "${init_args[@]}" default "$temp/registry"
    opam --cli=2.1 var --global in-creusot-ci=true # no GUI dependencies
    cp creusot-deps.opam "$CREUSOT_DATA_HOME/"
    opam switch create "$CREUSOT_DATA_HOME" -y
    ln -sfn ../_opam/bin/why3 "$CREUSOT_DATA_HOME/bin/why3"
    ln -sfn ../_opam/bin/why3find "$CREUSOT_DATA_HOME/bin/why3find"

    rustup toolchain install "$CREUSOT_RUST_TOOLCHAIN" --profile minimal --no-self-update --component rustc-dev,llvm-tools
    export RUSTUP_TOOLCHAIN="$CREUSOT_RUST_TOOLCHAIN"
    cargo install --locked --path cargo-creusot --root "$CREUSOT_DATA_HOME"
    cargo install --locked --path creusot-rustc --root "$CREUSOT_DATA_HOME/toolchains/$CREUSOT_RUST_TOOLCHAIN"
    cargo run --locked --bin creusot-install -- prelude provers why3-conf
    chmod -R a+rX "$CREUSOT_DATA_HOME"
    ln -s "${generation##*/}" "$generation.link"
    mv -Tf "$generation.link" "$QUALITY_BIN/models/creusot"
    trap - EXIT
)
