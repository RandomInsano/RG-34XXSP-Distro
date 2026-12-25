#!/usr/bin/env bash
# Fuzzes every target, starting from fuzz/seeds/<target>/ and the corpus of earlier runs.
# Usage: ci/fuzz-all.sh [seconds for the whole run, default 10]
# Uses all processor cores but one. An input also fails when it takes over 10 seconds or 1 GB of memory.
# Failing inputs land in fuzz/artifacts/<target>/; once fixed, copy them to fuzz/seeds/<target>/.
#
# Two traps in libFuzzer's fork mode shape this script. It starts its workers through a shell without quoting
# paths, so each target runs from a temporary folder: this repository's path may hold spaces. And its exit
# code is 0 after a crash, or when no worker started, so a run only passes if its log says that inputs were
# tried, that it ended cleanly, and it left no failing input. Keep it bash 3.2 compatible (macOS).
set -euo pipefail
cd "$(dirname "$0")/../fuzz"

NIGHTLY="${RG_FRONT_NIGHTLY:-nightly-2026-09-02}"
total_seconds="${1:-10}"
cores=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 2)
jobs=$((cores > 1 ? cores - 1 : 1))
triple=$(rustc "+$NIGHTLY" -vV | sed -n 's/^host: //p')

targets=$(cargo "+$NIGHTLY" fuzz list)
[ -n "$targets" ] || { echo "no fuzz targets found" >&2; exit 1; }
seconds_per_target=$((total_seconds / $(wc -w <<<"$targets")))
[ "$seconds_per_target" -ge 1 ] || seconds_per_target=1

# Build first, so that the time goes to fuzzing.
cargo "+$NIGHTLY" fuzz build --target "$triple" --target-dir target

work=$(mktemp -d /tmp/rg-front-fuzz.XXXXXX)
trap 'rm -rf "$work"' EXIT

fuzz_target() {
  local target=$1
  mkdir -p "corpus/$target" "seeds/$target" "artifacts/$target" "$work/$target/artifacts"
  cp "target/$triple/release/$target" "$work/$target/run"
  ln -s "$PWD/corpus/$target" "$work/$target/corpus"
  ln -s "$PWD/seeds/$target" "$work/$target/seeds"
  (cd "$work/$target" && ASAN_OPTIONS=detect_odr_violation=0 ./run corpus/ seeds/ -artifact_prefix=artifacts/ \
    -max_total_time="$seconds_per_target" -fork="$jobs" \
    -timeout=10 -rss_limit_mb=1024 -ignore_timeouts=0 -ignore_ooms=0) >"$work/$target/log" 2>&1 || true
  if [ -n "$(ls "$work/$target/artifacts")" ]; then
    cp "$work/$target/artifacts/"* "artifacts/$target/"
    return 1
  fi
  ! grep -q '^SUMMARY: ' "$work/$target/log" \
    && grep -qE '^#[1-9][0-9]*: cov: [1-9]' "$work/$target/log" \
    && grep -q '^INFO: exiting: 0 ' "$work/$target/log"
}

failed=""
for target in $targets; do
  echo "fuzzing $target for ${seconds_per_target}s with $jobs workers"
  if fuzz_target "$target"; then
    grep -E '^#[1-9][0-9]*: cov: ' "$work/$target/log" | tail -1
  else
    tail -40 "$work/$target/log" >&2
    failed="$failed $target"
  fi
done
if [ -n "$failed" ]; then
  echo "fuzzing failed for:$failed (inputs in fuzz/artifacts/<target>/)" >&2
  exit 1
fi
echo "fuzz-all: OK"
