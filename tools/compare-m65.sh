#!/usr/bin/env bash
# From this checkout, with both Rust revisions built in separate directories.
set -euo pipefail
: "${LEAN_MTG_BIN:?path to the pinned Lean mtg}"
: "${M6_BIN:?path to the M6 release rust-mtg}"
: "${M65_BIN:?path to the M6.5 release rust-mtg}"
runner="$(dirname "$M65_BIN")/examples/compare_cli"
input=$(mktemp)
trap 'rm -f "$input"' EXIT

compare() {
  printf '\n%s\n' "$1"
  "$runner" "$M6_BIN" "$M65_BIN" "$input"
  "$runner" "$LEAN_MTG_BIN" "$M65_BIN" "$input"
}

cp examples/life-loss.json "$input"
compare life
for size in 60 250; do
  jq -c --argjson n "$size" '
    first(.[] | select(.label == "shuffle")) .request |
    (.state.objects | first(.[] | select(.zone.type == "library"))) as $card |
    .state.nextObjectId = ($n + 1) |
    .state.objects = [range(1; $n + 1) as $i | $card | .id = $i | .card.id = $i] |
    .action.order = ([range(1; $n + 1)] | reverse)
  ' conformance/m1-differential.json > "$input"
  compare "reverse-$size"
done
jq -c '.[1].request' conformance/v5-additive-differential.json > "$input"
compare shortcut
jq -c '.[8].request' conformance/v6-conformance.json > "$input"
compare combat
jq -c '.[0].request' conformance/v7-conformance.json > "$input"
compare coverage
