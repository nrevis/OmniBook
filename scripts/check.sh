#!/bin/bash
# Keep the real library and the Windows user profile outside test runs.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
root=$(mktemp -d "${TMPDIR:-/tmp}/book-tests.XXXXXXXX")
trap 'rm -rf "$root"' EXIT
export HOME="$root" CFFIXED_USER_HOME="$root" LOCALAPPDATA="$root" TMPDIR="$root/"
export XDG_CONFIG_HOME="$root/.config" XDG_STATE_HOME="$root/.state" XDG_CACHE_HOME="$root/.cache"
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
