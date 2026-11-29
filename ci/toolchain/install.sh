#!/usr/bin/env bash
set -euo pipefail
recipe=$(dirname "$(realpath "$0")")
if [[ $1 == models ]]; then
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
    # The base fixes the dependency closure. Install the two missing decompressors
    # by verified package content; never refresh a floating apt index.
    fetch https://deb.debian.org/debian-security/pool/updates/main/libz/libzstd/zstd_1.5.7+dfsg-1+deb13u1_amd64.deb eec2690bbe69b317ae9adda028e87e44b60e11b39aeca44b83e325a765cc4a0a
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
