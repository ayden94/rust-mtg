# Keyword traits on the v8 adjudicator

Pass this request to `cargo run --locked --offline`. The hit would normally
be lethal. Absorb prevents two damage before the state-based check, so the
original object remains on the battlefield with two damage marked.

```json
{"version":8,"operation":"adjudicate","state":{"active":0,"priority":0,"turn":2,"nextId":100,"players":[{"life":20},{"life":20}],"objects":[{"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield","front":{"types":["creature"],"toughness":3,"traits23":{"absorb":[2]}}}]},"actions":[{"actor":0,"action":{"type":"apply","effects":[{"type":"change","subject":{"object":1},"kind":"damage","amount":4}]}}]}
```

`front.traits23` and `back.traits23` describe printed abilities. Designations
are state, not copiable text: player history is in `players[].traits23`;
permanent history in `status.traits23`; day/night and active-player spell
counts in `state.traits23`. Changeling and devoid are characteristic-defining
abilities: use `definitions:[{"kind":"changeling"}]` or
`definitions:[{"kind":"devoid"}]`. Harness uses the existing `resource22`
instruction. Timed gates and granted keywords are projected, never written to
the printed face. The ordinary casting and activation commands accept power-up
and teamwork through the same cost and stack machinery as other abilities.

The setup actions use a first-turn untap checkpoint with the starting decks
still in the library and any set-aside commanders in command. `setAgenda`
takes an outside drafted conspiracy card identity and a private name; `revealCompanion` takes an outside
card identity. Later `revealAgenda` and `takeCompanion` require priority.
Adjudication responses are **trusted checkpoints**, not player views; they
include private input. Use `view` for a player-facing projection.

[The ability ledger](../rules/abilities702.tsv) gives the test name and residual limit for each heading.
Run `cargo test --locked --offline --test judge_traits23` for runnable
examples, including rejected selections, missing choices and SBA interactions.
`judge_traits23` proves the remaining-damage bound, monotonic blessing
predicate and conservation of per-lane power-up cost reductions, including
spillover to generic mana. It does not prove the enclosing Rust
adapter, serialization, the completeness of the CR subtype list, timing of
all competing layer effects, or the truth of an imported checkpoint.
