#!/usr/bin/env bash
# Runs every check a commit must pass. Prints one line on success; on failure, names each failing step with
# the end of its output. Keep it bash 3.2 compatible (macOS).
set -uo pipefail
cd "$(dirname "$0")/.."

NIGHTLY="${RG_FRONT_NIGHTLY:-nightly-2026-09-02}"
HANDHELD=aarch64-unknown-linux-gnu
failed_steps=()
# alsa-sys asks pkg-config about ALSA, which a Mac does not have.
if [ "$(uname -s)" = Darwin ]; then
  export PKG_CONFIG="$PWD/ci/mac/pkg-config" PKG_CONFIG_ALLOW_CROSS=1
fi

run_step() {
  local name=$1
  shift
  local output
  if ! output=$("$@" 2>&1); then
    failed_steps+=("$name")
    echo "FAIL: $name" >&2
    tail -40 <<<"$output" >&2
  fi
}

require() {
  local what=$1
  shift
  "$@" >/dev/null 2>&1 || { echo "missing: $what; see BUILD.md" >&2; exit 1; }
}

require "cargo-deny" command -v cargo-deny
require "python3" command -v python3
require "the $NIGHTLY toolchain" cargo "+$NIGHTLY" --version
require "Rust's $HANDHELD target" test -d "$(rustc --print sysroot)/lib/rustlib/$HANDHELD/lib"

run_step "formatting" cargo fmt --all --check
run_step "formatting of fuzz targets" cargo fmt --manifest-path fuzz/Cargo.toml --check
run_step "conventions" ci/check-conventions.sh
run_step "clippy" cargo clippy --locked --all-targets -- -D warnings
run_step "clippy for the handheld" cargo clippy --locked --all-targets --target "$HANDHELD" -- -D warnings
run_step "tests" cargo test --locked
run_step "docs" env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
run_step "docs for the handheld" env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked --target "$HANDHELD"
run_step "dependencies" cargo deny --locked check
run_step "screenshot comparison" python3 ci/compare-screens.py --self-test
run_step "fuzz targets build" cargo "+$NIGHTLY" check --locked --manifest-path fuzz/Cargo.toml

if [ "${#failed_steps[@]}" -gt 0 ]; then
  echo "check-all: ${#failed_steps[@]} step(s) failed: ${failed_steps[*]}" >&2
  exit 1
fi
echo "check-all: OK"
