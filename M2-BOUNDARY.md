# M2: turn progression and proof boundary

The pinned M2 reference is `lean-mtg` `13ba7bb`, `docs/protocol-v3.md`,
`Mtg/Play/Turn.lean`, `Mtg/Play/Automatic.lean`, and `Mtg/Proofs/Play.lean`.
M2 inherits v1 and v2 and accepts v3 `act`/`advance` requests.

The actual functions in `src/progression.rs` are verified by
`cargo verus focus --offline --locked`:

- Step selection skips the first-turn draw and absent blockers/damage steps.
  Selecting untap after cleanup does not yet prove the turn counter,
  active-player swap, or reset of the land-played flag.
- On the first pass, the other seat gets the next decision. On the second
  pass, an empty stack advances the step and a nonempty stack resolves the
  top. This does not yet prove cursor and trace updates in the v3 adapter.
- Simultaneous loss gives a draw; exactly one loss gives the other seat a
  win; no loss continues. The boolean inputs must still be derived from
  life and the failed-draw marker from the same state.
- For six `u64` mana quantities, accepted payments cover each required
  color, have the exact required-plus-generic total, and conserve the
  total and each individual component after subtraction. The cast adapter
  calls this operation whenever all quantities fit; larger inputs use
  arithmetic outside the current proof.

The check reported 11 verified items through M2 and no errors.
Five inherited v2 and three new v3 CLI tests passed. A separate regression
checks that a `2^80` allocator survives typed request decoding. Twenty process-level
comparisons to Lean passed (casting, nonzero colored and generic costs,
errors, priority, suspension, resumption, lethal SBA, failed draw, cleanup,
and first-turn draw skip). These comparisons included full trace results
and excluded only human-readable diagnostics on errors. The adapter and
arbitrary-precision fallback are not covered by the core Verus proofs.
