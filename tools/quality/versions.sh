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
expect quint "$QUINT_VERSION" "$("$bin/quint" --version)"
models=$(realpath "$bin/models")
evaluator="$models/quint/rust-evaluator-v$QUINT_EVALUATOR_VERSION/quint_evaluator"
test -x "$evaluator"
echo "e9ddf0b63e9275b8684fb5b3a12f1f3e960851610260853ece9ffdea6c0857c0  $evaluator" | sha256sum --check --status
expect model-jre "$MODEL_JRE_VERSION-LTS" "$("$models/jre/bin/java" -XshowSettings:properties -version 2>&1 | sed -n 's/^ *java.runtime.version = //p')"
# Even `version` starts SANY with a temporary directory. Without TMPDIR the
# launcher tries to create ./tmp in the publisher's read-only checkout.
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
expect miri 'miri 0.1.0 (739adecd44 2026-11-24)' "$(RUSTUP_AUTO_INSTALL=0 cargo +"$MIRI_RUST_TOOLCHAIN" miri --version)"
# Exercise the actual interpreter, flag pair and prebuilt libstd while
# the publisher's checkout is read-only. No automatic sysroot setup.
(
    cd "$scratch"
    echo 'fn main() { assert_eq!(Vec::from([1_u8, 2]).len(), 2); }' > miri_probe.rs
    RUSTUP_AUTO_INSTALL=0 rustup run "$MIRI_RUST_TOOLCHAIN" miri --sysroot "$models/miri-$MIRI_RUST_TOOLCHAIN" \
        -Zmiri-strict-provenance -Zmiri-tree-borrows miri_probe.rs
)
expect apalache "$APALACHE_VERSION" "$(TMPDIR="$scratch" PATH="$models/jre/bin:$PATH" "$models/quint/apalache-dist-$APALACHE_VERSION/apalache/bin/apalache-mc" version)"
extractor="$models/aeneas"
expect aeneas "aeneas $AENEAS_VERSION" "$("$extractor/aeneas" -version)"
expect charon '0.1.329 (d8d7ce8db0d39b017f79d139ecf838134e22c14e)' "$("$extractor/charon" version)"
expect charon-rust "$CHARON_RUST_TOOLCHAIN" "$("$extractor/charon" toolchain-version)"
rustup run "$CHARON_RUST_TOOLCHAIN" rustc -V >/dev/null
expect extraction-lean "$EXTRACTION_LEAN_VERSION" "$("$extractor/lean/bin/lean" --version | sed -n 's/^Lean (version \([^,]*\),.*/\1/p')"
echo 'import Aeneas' | LEAN_PATH="$extractor/lib" "$extractor/lean/bin/lean" --stdin

export CREUSOT_DATA_HOME="$models/creusot" XDG_CONFIG_HOME="$scratch"
codec="$CREUSOT_DATA_HOME/bin"
expect creusot "cargo-creusot $CREUSOT_VERSION" "$("$codec/cargo-creusot" creusot version | sed -n '1p')"
expect why3 'Why3 platform, version 1.8.2+git' "$("$codec/why3" --version)"
expect why3find 'why3find v1.3.0+dev' "$("$codec/why3find" --version)"
driver="$CREUSOT_DATA_HOME/toolchains/$CREUSOT_RUST_TOOLCHAIN/bin/creusot-rustc"
# Check command status before comparing: two failed rustup invocations both
# produce empty stdout when the proof-only toolchain is missing.
compiler_version=$(rustup run "$CREUSOT_RUST_TOOLCHAIN" rustc -V)
driver_version=$(rustup run "$CREUSOT_RUST_TOOLCHAIN" "$driver" --version)
expect creusot-rust "$compiler_version" "$driver_version"
(cd "$codec" && sha256sum --check --status <<'SOLVERS'
80d41dd9cf4b024be7412e499f81960ddc63978f5d78a29311a05aaab125681a  alt-ergo
44d6ba3c78204de660489b282a6b2159fafbf57813e6795ca8b2e2b83257328e  z3
d38a79cf984592785eda41ec888d94ca107ac1f13058740238041e28c8472e51  cvc4
b265759b80da81b51df0eac26f6289630860617ed7cdce86f93352e4ce84e59f  cvc5
4201192af0efc5ac49c814745ca3e1eaf3998478083942018acce44834898a33  colibri2
SOLVERS
)

# Check in scratch: publisher validation mounts its checkout read-only. Compile
# an obligation so a version string cannot mask a missing driver, vstd or Z3.
(
    cd "$scratch"
    verus="$models/verus/verus-x86-linux"
    export RUSTUP_HOME="$models/verus/rustup" RUSTUP_TOOLCHAIN="$VERUS_RUST_TOOLCHAIN" RUSTUP_AUTO_INSTALL=0
    export VERUS_Z3_PATH="$verus/z3"
    # rustup can create an empty home even with auto-install disabled.
    test -x "$RUSTUP_HOME/toolchains/$VERUS_RUST_TOOLCHAIN-x86_64-unknown-linux-gnu/bin/rustc" || { echo 'Missing private Verus compiler' >&2; exit 1; }
    expect verus-rust "$VERUS_RUST_TOOLCHAIN" "$(rustup run "$VERUS_RUST_TOOLCHAIN" rustc -vV | sed -n 's/^release: //p')"
    expect verus "$VERUS_VERSION" "$("$verus/verus" --version | awk '$1 == "Version:" {print $2}')"
    echo "e583c4186a45e72411fa2cb2048401eed03f0f8e5f24694676a8f6271a50b765  $VERUS_Z3_PATH" | sha256sum --check --status
    cat > verus_probe.rs <<'RUST'
use vstd::prelude::*;
#[verus_spec(value => ensures value as int == x as int + 1)]
pub fn widen_then_increment(x: u8) -> u16 { x as u16 + 1 }
RUST
    "$verus/verus" --crate-type=lib --edition=2024 --no-cheating verus_probe.rs | grep -Fx 'verification results:: 1 verified, 0 errors'
)
