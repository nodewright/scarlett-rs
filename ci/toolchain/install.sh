#!/usr/bin/env bash
set -euo pipefail
recipe=$(dirname "$(realpath "$0")")
if [[ $1 == models || $1 == creusot || $1 == verus || $1 == miri ]]; then
    cd tools/quality # standalone native install; QUALITY_BIN is absolute
else
    cd /opt/recipe
fi
# shellcheck disable=SC1091
source versions.env
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT

fetch() {
    curl --proto '=https' --proto-redir '=https' --fail --silent --show-error --location --retry 3 "$1" -o "$temp/download"
    echo "$2  $temp/download" | sha256sum --check --status
}

if [[ $1 == system ]]; then
    # Add missing build prerequisites by verified Debian package content.
    fetch https://deb.debian.org/debian-security/pool/updates/main/libz/libzstd/zstd_1.5.7+dfsg-1+deb13u1_amd64.deb eec2690bbe69b317ae9adda028e87e44b60e11b39aeca44b83e325a765cc4a0a
    dpkg -i "$temp/download"
    deb=https://deb.debian.org/debian/pool/main
    # opam extracts zip and tar.bz2 archives and syncs the pinned local registry.
    fetch "$deb/b/bzip2/bzip2_1.0.8-6_amd64.deb" 6b5fbe71f0fc41e85919bc4b3c514e6c47577c5005dbf1f5af6e4a49cc221aab
    dpkg -i "$temp/download"
    fetch "$deb/u/unzip/unzip_6.0-29+deb13u1_amd64.deb" fc11f8736bdec6fc46a6864f75bce0c8206a790df37dbcab5ddb25b1bf0f58f0
    dpkg -i "$temp/download"
    fetch "$deb/p/popt/libpopt0_1.19+dfsg-2_amd64.deb" 07f649b706852af937654295697dcfc7858f3295718ec18681dce1704663e4f2
    dpkg -i "$temp/download"
    fetch "$deb/r/rsync/rsync_3.5.0+ds1-0+deb13u2_amd64.deb" ae4136280d73f307f0908d9aa8e0f05d94b9ad8c35124ba9b83cb994c2f337e8
    dpkg -i "$temp/download"
    fetch "$deb/m/m4/m4_1.4.19-8_amd64.deb" 221b3e224708c1da2a1a88b6824380593579b2254ae7d914afa14cbd5d343334
    dpkg -i "$temp/download"
    fetch "$deb/a/autoconf/autoconf_2.72-3.1_all.deb" 0de76b647b0afb6c7934999aaefeb463656c147672464a367df1019969e77af3
    dpkg -i "$temp/download"
    fetch "$deb/g/gmp/libgmpxx4ldbl_6.3.0+dfsg-3_amd64.deb" 344c4cc65d955ac1b0f0a390d8bf5ad288fb1fda9e9f31f86d43ea6098eae603
    dpkg -i "$temp/download"
    fetch "$deb/g/gmp/libgmp-dev_6.3.0+dfsg-3_amd64.deb" 68f392cc03f896ecc3764eb4844d2a898ff016f47dda160465f152f811152b81
    dpkg -i "$temp/download"
    fetch "$deb/z/zlib/zlib1g-dev_1.3.dfsg+really1.3.1-1+deb13u1_amd64.deb" 88ebb839a7a54c97dceb647e2a2bfa2451d6f440801ceef3d56f654022637eb9
    dpkg -i "$temp/download"
    fetch https://deb.debian.org/debian/pool/main/x/xz-utils/xz-utils_5.8.1-1+deb13u2_amd64.deb 66b060ef2f09722c947ba019da5e9a63f6bac9d7bf90b32339a72c0390acc53f
    dpkg -i "$temp/download"
    exit
fi

install_models() {
    local models="$QUALITY_BIN/models"
    local evaluator="$models/quint/rust-evaluator-v$QUINT_EVALUATOR_VERSION"
    local apalache="$models/quint/apalache-dist-$APALACHE_VERSION/apalache"
    mkdir -p "$evaluator" "$apalache" "$models/jre"
    fetch "https://github.com/quint-co/quint/releases/download/v$QUINT_VERSION/quint-linux-amd64" 97168714b661bda7383383f1104e1482d2fc5bda245ac8f49d292c17464c0b39
    install -m755 "$temp/download" "$QUALITY_BIN/quint"
    fetch "https://github.com/quint-co/quint/releases/download/evaluator/v$QUINT_EVALUATOR_VERSION/quint_evaluator-x86_64-unknown-linux-gnu.tar.gz" 774020b648a887f511d040fd564a8223c62a996b80f8dc50ea24d8630235be51
    tar -xf "$temp/download" -C "$evaluator" quint_evaluator
    fetch "https://github.com/apalache-mc/apalache/releases/download/v$APALACHE_VERSION/apalache-$APALACHE_VERSION.tgz" a756e96af249bf33cd7629667a49472cb26ac8227c48583da139b414834d59df
    tar -xf "$temp/download" -C "$apalache" --strip-components=1
    fetch "https://github.com/adoptium/temurin21-binaries/releases/download/jdk-$MODEL_JRE_VERSION/OpenJDK21U-jre_x64_linux_hotspot_${MODEL_JRE_VERSION/+/_}.tar.gz" 18f44fab9065217f3ba61d0eef8a7b5f3c3713aa7293001b0d4ac10ede3850f0
    tar -xf "$temp/download" -C "$models/jre" --strip-components=1
    # shellcheck source=/dev/null
    source "$recipe/install-extractor.sh"
    install_extractor
}
if [[ $1 == models ]]; then install_models; exit; fi
install_miri() (
    set -euo pipefail
    rustup toolchain install "$MIRI_RUST_TOOLCHAIN" --profile minimal --component miri,rust-src --no-self-update
    # CI verifies as the caller's UID with a fresh HOME, so prebuild libstd
    # outside the provisioning user's cache. The test job never runs setup.
    export MIRI_SYSROOT="$QUALITY_BIN/models/miri-$MIRI_RUST_TOOLCHAIN"
    CARGO_HOME="$temp/cargo" cargo +"$MIRI_RUST_TOOLCHAIN" miri setup
    chmod -R a+rX "$MIRI_SYSROOT"
)
if [[ $1 == miri ]]; then install_miri; exit; fi
install_verus() (
    set -euo pipefail
    mkdir -p "$QUALITY_BIN/models"
    local generation
    generation=$(mktemp -d "$QUALITY_BIN/models/verus-$VERUS_VERSION.XXXXXX")
    trap 'rm -rf -- "$generation" "$generation.link"' EXIT
    fetch "https://github.com/verus-lang/verus/releases/download/release/$VERUS_VERSION/verus-$VERUS_VERSION-x86-linux.zip" 1cb9ec46bb68674a46697f1abb50b2471eda7bd91604cc5fca616821678acb16
    unzip -q "$temp/download" -d "$generation"
    export RUSTUP_HOME="$generation/rustup"
    rustup toolchain install "$VERUS_RUST_TOOLCHAIN" --profile minimal --no-self-update
    rustup run "$VERUS_RUST_TOOLCHAIN" "$generation/verus-x86-linux/verus" --version
    chmod -R a+rX "$generation"
    ln -s "${generation##*/}" "$generation.link"
    mv -Tf "$generation.link" "$QUALITY_BIN/models/verus"
    trap - EXIT
)
if [[ $1 == verus ]]; then install_verus; exit; fi
if [[ $1 == creusot || $1 == image-creusot ]]; then
    # shellcheck source=/dev/null
    source "$recipe/install-creusot.sh"
    install_creusot "$1"
    exit
fi

mkdir -p "$QUALITY_BIN" "$HOME/lean"
test "$(go env GOVERSION)" = "go$(cat go-version)"
release=https://github.com
binary() {
    fetch "$release/$1" "$2"
    tar -xOf "$temp/download" "$3" > "$QUALITY_BIN/${3##*/}"
    chmod 755 "$QUALITY_BIN/${3##*/}"
}
binary "go-task/task/releases/download/v$TASK_VERSION/task_linux_amd64.tar.gz" 680859dbb4d881a9c72d4d9a8f510825450849af8567deacd7302c01124416fb task
binary "taiki-e/cargo-llvm-cov/releases/download/v$LLVM_COV_VERSION/cargo-llvm-cov-x86_64-unknown-linux-musl.tar.gz" 8d863ab2df1fb53d4f41052b3fa4627ac003d00c46a6388ce037d17472c504ef cargo-llvm-cov
audit="cargo-audit-x86_64-unknown-linux-musl-v$AUDIT_VERSION"
binary "rustsec/rustsec/releases/download/cargo-audit%2Fv$AUDIT_VERSION/$audit.tgz" 4f01c74ed84b2dffd0b1d37012a62cdf2a92c96e25bdf8eec7fcc0d4d3eb7811 "$audit/cargo-audit"
binary "lycheeverse/lychee/releases/download/lychee-v$LYCHEE_VERSION/lychee-x86_64-unknown-linux-musl.tar.gz" 73657a111819a30c47c08352896796f23d64e4eb2b3ed39b6d32149241566fc5 lychee-x86_64-unknown-linux-musl/lychee
binary "zizmorcore/zizmor/releases/download/v$ZIZMOR_VERSION/zizmor-x86_64-unknown-linux-gnu.tar.gz" 3e6a301c7a820a2501915f5a9de8c0486da82bdec7965f068477538a98743d43 zizmor
binary "rhysd/actionlint/releases/download/v$ACTIONLINT_VERSION/actionlint_${ACTIONLINT_VERSION}_linux_amd64.tar.gz" 8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8 actionlint
binary "koalaman/shellcheck/releases/download/v0.11.0/shellcheck-v0.11.0.linux.x86_64.tar.xz" 8c3be12b05d5c177a04c29e3c78ce89ac86f1595681cab149b65b97c4e227198 shellcheck-v0.11.0/shellcheck
fetch "$release/hadolint/hadolint/releases/download/v$HADOLINT_VERSION/hadolint-linux-x86_64" "$HADOLINT_LINUX_SHA256"
install -m755 "$temp/download" "$QUALITY_BIN/hadolint"

lean_version=$(sed -n 's|^leanprover/lean4:v||p' lean-toolchain)
fetch "$release/leanprover/lean4/releases/download/v$lean_version/lean-$lean_version-linux.tar.zst" caaa98356098c85dc0fcbbd28e1ec66f39eb6551829972b752ff20e1286b646b
tar -xf "$temp/download" -C "$HOME/lean" --strip-components=1

rust=$(sed -n 's/^channel = "\([0-9.]*\)"$/\1/p' rust-toolchain.toml)
[[ $rust =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
fetch https://static.rust-lang.org/rustup/archive/1.29.3/x86_64-unknown-linux-gnu/rustup-init b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55
install -m755 "$temp/download" "$temp/rustup-init"
"$temp/rustup-init" -y --no-modify-path --profile minimal --default-toolchain "$rust"
rustup set auto-self-update disable
rustup show active-toolchain # materialize the components from rust-toolchain.toml
CARGO_HOME="$temp/cargo" cargo install --locked --root "$HOME/.cargo" --version "=$KANI_VERSION" kani-verifier
fetch "$release/model-checking/kani/releases/download/kani-$KANI_VERSION/kani-$KANI_VERSION-x86_64-unknown-linux-gnu.tar.gz" 32e2b484d73ede0bbf64a2cf0879c4259422497d8aec4ee67d448de9ae7843d3
cargo kani setup --use-local-bundle "$temp/download"
install_models
install_miri
install_verus
