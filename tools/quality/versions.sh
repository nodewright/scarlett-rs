#!/usr/bin/env bash
set -euo pipefail
expect() {
    if [[ $2 != "$3" ]]; then
        printf '%s: expected %s; found %s\n' "$1" "$2" "$3" >&2
        exit 1
    fi
}
bin=${QUALITY_BIN:-target/quality-tools/bin}
rust=$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)
if ! [[ $rust =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && -z ${RUSTC_BOOTSTRAP:-} ]]; then
    echo "Expected an exact stable Rust release without RUSTC_BOOTSTRAP" >&2
    exit 1
fi
expect rustc "$rust" "$(rustc -vV | sed -n 's/^release: //p')"
expect cargo "$rust" "$(cargo -V | awk '{print $2}')"
for path in "$(rustup which rustfmt)" "$(rustup which cargo-clippy)" "$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin/llvm-cov"; do
    test -x "$path" || { echo "Missing Rust component: $path" >&2; exit 1; }
done
expect go "go$(awk '/^go /{print $2}' tools/quality/go.mod)" "$(go env GOVERSION)"
expect task "$TASK_VERSION" "$(task --version)"
expect lean "$(sed 's|.*:v||' lean-toolchain)" "$(lean --version | sed -n 's/^Lean (version \([^,]*\),.*/\1/p')"
expect kani "Kani Rust Verifier $KANI_VERSION (cargo plugin)" "$(cargo kani --version | sed -n '1p')"
expect cbmc "$CBMC_VERSION" "$("${KANI_HOME:-$HOME/.kani}/kani-$KANI_VERSION/bin/cbmc" --version | awk '{print $1}')"
expect coverage "cargo-llvm-cov $LLVM_COV_VERSION" "$("$bin/cargo-llvm-cov" llvm-cov --version)"
expect audit "cargo-audit-audit $AUDIT_VERSION" "$("$bin/cargo-audit" audit --version)"
expect lychee "lychee $LYCHEE_VERSION" "$("$bin/lychee" --version)"
expect zizmor "zizmor $ZIZMOR_VERSION" "$("$bin/zizmor" --version)"
expect actionlint "$ACTIONLINT_VERSION" "$("$bin/actionlint" -version | sed -n '1s/^v\{0,1\}//p')"
expect hadolint "Haskell Dockerfile Linter $HADOLINT_VERSION" "$("$bin/hadolint" --version)"
