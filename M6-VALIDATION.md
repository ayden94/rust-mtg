# M6 catalog and differential validation

The reference is `ayden94/lean-mtg@13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2`.
The Rust endpoint implements revision `oracle-2026-12-11-m6.1`. It exposes five
executable basic-land profiles and two registered unsupported cards. An
unregistered ID is not a successful no-op, nor is it known to be out of scope.
The v7 lookup returns a typed v3 profile; it does not execute a game action.

Fifteen live requests matched Lean: full coverage, all seven registered IDs,
revision and shape errors, unknown identity, and the resolved green profile
used in v3. `v7-conformance.json` contains the request recipes. The Rust CLI
regression also feeds the actual lookup result for each of the five basic
lands into v3 and checks that only the expected mana lane increases.

## Synthetic inventory check (2026-12-29)

The measured Rust release CLI and the pinned Lean `tools/OracleInventory.lean`
produced identical parsed reports, including order, on a synthetic stream.
For zero-based rows 0–39,411, use the seven registered IDs in Lean coverage
order, then unique `synthetic-<row>` IDs. Use `lang: "en"`, `games: ["paper"]`
and cycle Legacy status through `legal`, `banned`, `restricted` for the
first 31,543 rows; use `not_legal` thereafter. The selected rows comprised
5 executable, 2 unsupported and 31,536 unclassified profiles. Both tools
also rejected a duplicated first row, a single-row truncation and a malformed
second line without emitting a partial report. This tests the filter and
reporting path, not the authenticity or contents of a real export.

## Private inventory

The following inventory and XMage results are historical snapshot evidence,
not part of the 2026-12-29 synthetic regression and cross-CLI rerun.
The original source is the 2026-12-11 22:01 UTC Oracle export described in the
reference's `docs/m6-scope.md`, not a file distributed with this repository.
Use the pinned English paper Legacy selection, including banned and
restricted rows. Verify the local compressed bytes before execution:

```sh
set -o pipefail
printf '%s  %s\n' b00ad92da4b00fe5480af2406b263d98c866bef76c9cb97c872f61ae23af5f5b "$ORACLE_JSONL_GZ" |
  shasum -a 256 -c &&
  gzip -dc "$ORACLE_JSONL_GZ" |
  /path/to/rust-mtg --oracle-inventory > "$PRIVATE_REPORT"
```

Keep both paths outside the checkout. The Rust and Lean structured reports
agreed on every row and its order: 39,412 source records, 31,543 in scope,
5 executable profiles, 2 unsupported profiles and 31,536 with no
ability classification (`abilities: null`). These counts measure inventory,
not playable interactions or proof coverage.

The pinned Lean tool and the Rust CLI also rejected three synthetic inputs:
a duplicate in-scope identity, malformed JSON on the second line, and a
truncated but well-formed inventory. All six runs exited unsuccessfully
without emitting a partial report on stdout. `cargo test --test inventory`
keeps the Rust regression runnable without access to the private export.

## Ruling and independent-engine checks

Rust v4 showed a tapped Druid with one counter and a pending untap ability,
then an untapped Druid after resolution. The second unassisted activation
put the source in the graveyard before resolution. With Vizier, placement
became zero, but the ability still resolved and the second cycle increased
green mana to two. That is not a counter-placement prohibition.

The four selected tests in `magefree/mage@275e0a5956ddb59f8431edcd97d7b542ae8f06bc`
passed again: `FirstStrikeTest#firstStrikeAttacker`, `#firstStrikeBlocker`,
and `DevotedDruidTest#test_PutCounter_Normal`, `#test_PutCounter_ModifiedToZeroCounters`.
Rust and Lean agreed with the independent survival and untap observations.
In our typed combat recipes, neither player took damage. This is not
full-state equivalence or full execution of the named upstream cards.

No new proof of Oracle fidelity or cross-engine equivalence is asserted.
The source corpus, ruling text and dumps, upstream engine code and generated
inventory reports are not part of this repository.
