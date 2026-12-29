#!/usr/bin/env bash
# Verify the original bytes before comparing the independent ID extraction.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/.."
source_file=$(mktemp)
trap 'rm -f "$source_file"' EXIT
# One extra byte makes appended data fail without staging an unbounded input.
head -c 985614 > "$source_file"
expected=524f5195a1e5f54bb13c735edf399ac717a4458e2713f398d1a3e6877186b829
actual=$(shasum -a 256 < "$source_file")
if [[ ${actual%% *} != "$expected" ]]; then
  echo "Expected the unmodified 2026-11-06 CR text (SHA-256 $expected)" >&2
  exit 1
fi
awk '
  { sub(/\r$/, "") }
  /^1\. Game Concepts$/ { ++starts }
  starts != 2 { next }
  /^Glossary$/ { exit }
  /^[1-9][0-9]*\./ {
    sub(/\.$/, "", $1)
    printf "%d\t%s\n", NR, $1
  }
' "$source_file" | diff -u rules/cr-20261106.tsv -
cargo run --locked --quiet --example cr_references < "$source_file" |
  diff -u rules/references.tsv -
