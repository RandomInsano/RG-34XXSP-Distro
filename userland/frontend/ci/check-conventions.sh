#!/usr/bin/env bash
# Checks the rules in CLAUDE.md that the compiler and clippy cannot see. Prints one line per violation and
# exits 1 if there are any. Keep it bash 3.2 compatible (macOS).
set -uo pipefail
cd "$(dirname "$0")/.."

failures=0
fail() {
  echo "conventions: $*" >&2
  failures=$((failures + 1))
}

rust_sources() {
  find src -name '*.rs' | sort
}

# Fails with a message for every line of standard input.
fail_each() {
  local hit
  while read -r hit; do fail "$1: $hit"; done
}

# Each module opens with a //! doc saying what it is for.
check_module_docs() {
  local file
  for file in $(rust_sources); do
    grep -m1 -v '^[[:space:]]*$' "$file" | grep -q '^//!' || fail "$file must open with a //! module doc"
  done
}

# Tests read as sentences.
check_test_names() {
  fail_each "test name should read as a sentence" < <(
    rust_sources | xargs grep -nE '^[[:space:]]*fn test([0-9_]|\()')
}

# The test module is the last thing in its file.
check_test_module_is_last() {
  local file
  for file in $(rust_sources); do
    fail_each "only the test module may follow #[cfg(test)] in $file" < <(
      awk 'seen && /^[^[:space:]}]/ && !/^mod tests \{$/ { print NR ": " $0 }
        /^#\[cfg\(test\)\]/ { seen = 1 }' "$file")
  done
}

# unsafe stays in the modules that wrap C libraries and the hardware.
check_unsafe_stays_in_sys() {
  fail_each "unsafe is only allowed in src/sys/" < <(
    rust_sources | grep -v '^src/sys/' | xargs grep -nE 'unsafe_code')
}

# Numbers from files need checked arithmetic; only drawing and sound calculate freely. src/lib.rs exempts tests.
check_arithmetic_exemptions() {
  fail_each "only src/draw/ and src/sound/ may allow this" < <(
    rust_sources | grep -vE '^src/(draw|sound)/|^src/lib\.rs$' \
      | xargs grep -nE 'clippy::(arithmetic_side_effects|as_conversions)')
}

# Menu logic runs without a device.
check_menus_do_not_use_the_device() {
  fail_each "menu logic must not use src/sys/" < <(
    rust_sources | grep -E '^src/menu(/|\.rs$)' | xargs grep -nE '\bsys::' /dev/null)
}

# A parser of outside input has a fuzz target named after its module (src/a/b.rs -> a_b). A fixed list of
# words, such as the buttons, needs none.
check_parsers_have_fuzz_targets() {
  local file target
  for file in $(rust_sources | grep -v '^src/key\.rs$' \
    | xargs grep -lE 'impl(<[^>]*>)? (FromStr|TryFrom<&.*(\[u8\]|str)>) for|pub(\([a-z]+\))? fn (parse|decode|read)[a-z_]*\('); do
    target=$(sed -E 's#^src/##; s#(/mod)?\.rs$##; s#/#_#g' <<<"$file")
    [ -f "fuzz/fuzz_targets/$target.rs" ] || fail "$file parses input but fuzz/fuzz_targets/$target.rs is missing"
  done
}

# cargo fuzz ignores a target that is not listed.
check_fuzz_targets_are_registered() {
  local file
  for file in fuzz/fuzz_targets/*.rs; do
    grep -qF "path = \"${file#fuzz/}\"" fuzz/Cargo.toml || fail "$file has no [[bin]] entry in fuzz/Cargo.toml"
  done
}

check_module_docs
check_test_names
check_test_module_is_last
check_unsafe_stays_in_sys
check_arithmetic_exemptions
check_menus_do_not_use_the_device
check_parsers_have_fuzz_targets
check_fuzz_targets_are_registered

[ "$failures" -eq 0 ]
