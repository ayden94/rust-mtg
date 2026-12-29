# Scenario validation from M1 to M6

Each section records the checks **at that milestone**. Later proofs changed
some limits, particularly for large integers and replay. See the [M6.5
ledger](m65-proofs.md) for those changes. The [M6 comparison](comparison.md)
uses the same Lean reference, `ayden94/lean-mtg@13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2`.

| Scenario | What the check exercises |
| --- | --- |
| [M1 / v2](#m1-objects-and-zones) | Physical identity, zone changes and shuffles |
| [M2 / v3](#m2-turn-progression) | Priority, payment, suspension and resumption |
| [M3 / v4](#m3-combos) | Ordered traces and last-known information |
| [M4 / v5](#m4-loops) | Recurrence, finite jumps and intervention |
| [M5 / v6](#m5-combat-and-layers) | Combat, continuous effects and face changes |
| [M6 / v7](#m6-catalog-and-comparisons) | Catalog identity, profile handoff and synthetic inventory |

## M1 objects and zones

M1 extended the M0 life CLI. The v2 scope is trusted state validation, one move or recorded shuffle,
multi-action replay, and baseline player view. Physical card IDs and current
object IDs are distinct. An ordinary move preserves the card, assigns the
allocator's current ID, increments the allocator, and clears counters. A
failed replay includes the action index and returns no partial state. The
view does not authenticate its supplied viewer.

`cargo test --locked --test v2` covers five process regressions, including
feeding the snapshot returned at `u64::MAX` into a second move. During
snapshot development, requests matched Lean for 75 runs (11 core scenarios, five numeric/shape
probes, and 59 generated moves and shuffles). JSON values and exit codes were
compared, excluding only diagnostics on rejected requests. The 64-bit
allocator boundary was compared without converting numbers to floating point.

The 11 core requests are in `conformance/m1-differential.json`. Run them
against both CLIs from the Rust root with `LEAN_MTG_BIN` set to the pinned
executable:

```sh
MTG_CONFORMANCE_FIXTURES=conformance/m1-differential.json \
  cargo test --locked --test conformance -- --ignored
```

`cargo verus focus --locked` verified the executable `u64` cursor increment
that moves call, including its overflow signal. The fallback uses arbitrary
precision, so `u64::MAX` still yields a fresh ID and a valid incremented
cursor. At M1, Verus did not cover fallback arithmetic, structural
preservation after a move, permutation preservation after a shuffle or
visibility noninterference. Tests alone did not establish those Lean claims.

## M2 turn progression

The pinned M2 reference is `lean-mtg` `13ba7bb`, `docs/protocol-v3.md`,
`Mtg/Play/Turn.lean`, `Mtg/Play/Automatic.lean`, and `Mtg/Proofs/Play.lean`.
M2 inherits v1 and v2 and accepts v3 `act`/`advance` requests.

The actual functions in `src/progression.rs` are verified by
`cargo verus focus --offline --locked`:

- Step selection skips the first-turn draw and absent blockers/damage steps.
  Selecting untap after cleanup did not prove the turn counter,
  active-player swap, or reset of the land-played flag.
- On the first pass, the other seat gets the next decision. On the second
  pass, an empty stack advances the step and a nonempty stack resolves the
  top. This did not prove cursor and trace updates in the v3 adapter.
- Simultaneous loss gives a draw; exactly one loss gives the other seat a
  win; no loss continues. The boolean inputs must still be derived from
  life and the failed-draw marker from the same state.
- For six `u64` mana quantities, accepted payments cover each required
  color, have the exact required-plus-generic total, and conserve the
  total and each individual component after subtraction. The cast adapter
  calls this operation whenever all quantities fit; larger inputs use
  arithmetic outside the M2 proof.

The check reported 11 verified items through M2 and no errors.
Five inherited v2 and three new v3 CLI tests passed. A separate regression
checks that a `2^80` allocator survives typed request decoding. Twenty process-level
comparisons to Lean passed (casting, nonzero colored and generic costs,
errors, priority, suspension, resumption, lethal SBA, failed draw, cleanup,
and first-turn draw skip). These comparisons included full trace results
and excluded only human-readable diagnostics on errors. The adapter and
arbitrary-precision fallback are not covered by the core Verus proofs.

## M3 combos

The comparison used actual stdin/stdout processes. Exit code, JSON value
including ordered rule-linked traces, and stderr match in 70 requests;
only explanatory text on rejected requests is excluded:

| Requests | Scenarios |
| ---: | --- |
| 18 | Basalt and Mana Reflection, fuel checkpoints, two applicable replacements, ordering mistakes, and taking or declining an optional ability |
| 16 | Druid with and without Vizier through two cycles, paying the cost before the ability resolves |
| 15 | Doll/Pariah recurrence as ordinary v4 states, and Seal of Cleansing destroying an object while its old ability is still on the stack |
| 21 | Original effect composition, token creation and ceasing, mixed-controller APNAP, duplicate order rejection, and own-death exact-graveyard identity |

No named card determines engine behavior: the fixtures declare typed
profiles. The dying fixture's conditional trigger saw its pre-death counter
and returned the physical card to hand as a new object. A second queued
death trigger could not follow the card into its new zone.

At M3, v4 orchestration and structural snapshot validation were outside
Verus. The runner called checked payment and priority functions, but the
proofs did not cover whole-event replacement, APNAP,
last-known state, or arbitrary-precision reserve equivariance. Matching the
shared traces is not evidence of a general loop verdict or proof. The
Lean `Reserve` identities and the v5 replay/certificate checks must be
handled explicitly before claiming M4 parity.

## M4 loops

The baseline is Lean v5 at `13ba7bb`. The analysis runs the Rust v4 transition
on each proposed action, only allowing a priority-to-priority segment.
It checks the whole state for exact recurrence, or a whole-state additive
candidate plus the resource guard at every action. Unverified budgets and
failed guards never become draws.

The runner factors away excess mana and a positive singleton mark on an
indestructible creature while processing a priority action. When returning
the state it restores the reserves, except mana after an ended step and
damage on an object whose mark no longer exists. Shortcuts only use a
finite round count. Potential intervention is distinct from accepting a
finite proposal or explicitly declining intervention.

`cargo verus focus --offline --locked` reported 13 verified items and no
errors, and inherited v1–v3 Rust regression tests passed. The new verifier
claims are the executable bounded mana cap and the arithmetic law that
an affordable demand leaves the same core under an arbitrary natural
offset. The Rust v4 adapter and v5 evaluation orchestration are not
Verus-verified, and this is **not** the Lean full-state `certified_jump`
theorem. At M4, large resource arithmetic used the unverified BigUint path.

Compared complete JSON results and exit status; diagnostic text alone was
excluded on errors. All 70 v4 requests still matched after introducing
reserve factoring. All 25 v5 requests matched, including:

- exact repetition, finite Druid bounds, action and automatic budgets;
- one million accepted additive rounds yielding 3,000,000 colorless mana;
- mandatory no-intervention draw, an opposed chain with pending
  intervention, explicit two-player decline, finite acceptance, and Seal
  of Cleansing as a different legal action at a reconstructed checkpoint;
- a growing non-indestructible damage mark that remains `unknown` without a
  certificate and can still be replayed finitely.

The live comparison runner uses arrays of `{"label": "...", "request": {...}}`
records. It ignores recorded response columns and invokes both executables.
On macOS, separate fixture paths with `:`:

```sh
LEAN_MTG_BIN=/path/to/pinned/mtg \
MTG_CONFORMANCE_FIXTURES=v5-exact-differential.json:v5-additive-differential.json:v5-guard-differential.json \
cargo test --offline --locked --test conformance -- --ignored
```

Use the v1 differential test for noncanonical number spellings and
duplicate object keys; the scenario runner consumes structured JSON.

## M5 combat and layers

The Rust v6 endpoint replays trusted combat recipes from the declaration
boundary. It does not consume response snapshots as new input or extend the
v5 recurrence contract to combat.

The `v6-conformance.json` fixture array contains 52 requests. Both CLIs ran
all of them, matching structural JSON and process status. Only explanatory
error prose was excluded. Cases cover scoped layers, declarations and
intermediate cursors, strike history, simultaneous lethal damage and life
loss, removal from combat, control regained after departure, alternate and
additional costs, invalidated spell targets, hidden and transforming faces,
and explicit APNAP trigger ordering and token creation.

```sh
LEAN_MTG_BIN=/path/to/pinned/mtg MTG_CONFORMANCE_FIXTURES=v6-conformance.json \
  cargo test --offline --locked --test conformance -- --ignored
```

The final run also covered the inherited Rust tests and 106 live v1, v4 and
v5 differential requests. `cargo verus focus --offline --locked` reported
13 verified and no errors. The v6 endpoint reuses the verified bounded
mana payment and allocation arithmetic. Cost assembly, arbitrary-precision
fallbacks, combat, and the face transition as a whole are not covered by
these Verus obligations. The unchanged battlefield ID on face transitions
was checked by differential execution, not by a Rust theorem equivalent to
Lean's `transform_preservesObject`.

## M6 catalog and comparisons

The Rust endpoint implements revision `oracle-2026-12-11-m6.1`. It exposes five
executable basic-land profiles and two registered unsupported cards. An
unregistered ID is not a successful no-op, nor is it known to be out of scope.
The v7 lookup returns a typed v3 profile; it does not execute a game action.

Fifteen live requests matched Lean: full coverage, all seven registered IDs,
revision and shape errors, unknown identity, and the resolved green profile
used in v3. `v7-conformance.json` contains the request recipes. The Rust CLI
regression also feeds the actual lookup result for each of the five basic
lands into v3 and checks that only the expected mana lane increases.

### Synthetic inventory check (2026-12-29)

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

### Private inventory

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

### Ruling and independent-engine checks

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
