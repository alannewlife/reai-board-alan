# Put the project-local Rust toolchain on PATH.
#
#   source scripts/env.sh
#
# The toolchain lives in .toolchain/ (RUSTUP_HOME + CARGO_HOME), so nothing
# outside this project is installed or modified. It is not on PATH by default;
# source this file in each new terminal before running cargo.
if [ -n "${ZSH_VERSION:-}" ]; then
  here="${(%):-%x}"
else
  here="${BASH_SOURCE[0]}"
fi
here="$(cd "$(dirname "$here")/.." && pwd)"

export RUSTUP_HOME="$here/.toolchain/rustup"
export CARGO_HOME="$here/.toolchain/cargo"
export PATH="$here/.toolchain/cargo/bin:$PATH"

# Tauri uses a signing identity from the local keychain for release bundles.
if [ "$(uname -s)" = Darwin ] && [ -z "${APPLE_SIGNING_IDENTITY:-}" ]; then
  reai_signing_identity="${REAI_CODESIGN_ID:-$(security find-identity -v -p codesigning 2>/dev/null |
    sed -nE 's/^.*"((Apple Development|Developer ID Application)[^"]*)".*/\1/p' |
    head -n 1)}"
  if [ -n "$reai_signing_identity" ]; then
    export APPLE_SIGNING_IDENTITY="$reai_signing_identity"
  fi
  unset reai_signing_identity
fi
