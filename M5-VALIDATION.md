# M5 local validation

Reference: `ayden94/lean-mtg@13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2`.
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
