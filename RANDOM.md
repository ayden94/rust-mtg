# Recorded flips and rolls (v8)

`random` is an effect, not a source of entropy. A trusted adjudicator supplies
the outcomes, applicable overrides, rerolls and net modifier. The engine checks
the record and selects effects; it cannot verify equal probability, consent to
a substitute, call timing or the authenticity of the record. Keep future
outcomes private. A replay uses the **same** record; repeated execution of the
same program does not draw fresh randomness.

Example `apply` command, with a tied minimum resolved by the second offered
option (original die index 2):

```json
{
  "actor": 0,
  "choices": [1],
  "action": {
    "type": "apply",
    "effects": [{
      "type": "random",
      "instruction": {
        "type": "roll",
        "sides": 6,
        "count": 3,
        "rounds": [{"rolls": [2, 6, 2]}],
        "ignore": "lowest",
        "modifier": -1,
        "table": [{
          "min": 6, "max": 6,
          "effects": [{"type": "change", "subject": "controller", "kind": "gainLife", "amount": 2}]
        }]
      }
    }]
  }
}
```

The retained faces are `[2,6]`, the modified results `[1,5]`, and the total
6. Without `choices`, this command requests a decision and commits no events.

## Instruction forms

The frame controller is the player flipping or rolling. All branch lists use
the normal `Effect` schema. Unknown fields are rejected.

- `{"type":"flip","result":"heads","heads":[],"tails":[]}` selects by side
  without declaring a winner (705.1–2).
- `{"type":"call","call":"tails","result":"heads","win":[],"lose":[]}`
  compares the call with the effective side. Omitting `call` requests the
  controller's choice (`heads`, `tails` in that order). Both forms accept an
  optional `forced` side. Only `call` accepts `forceWin:true` to override the
  comparison for the flipper (705.3). The `coinFlipped` event records the
  effective side; only called flips report `call` and `won`.
- `roll` requires positive `sides` (u32), `count` (u16) and a sequence of
  `rounds`. Each `rolls` array has exactly `count` faces in `1..=sides`.
  An optional `reroll:{"index":0,"result":4}` replaces one zero-based entry
  before applying the uniform, signed i32 `modifier` (default 0) to each
  retained die. Optional `ignore` removes one of at least two dice:
  `lowest` uses all tied minima as options, `choose` offers all indices.
  Options follow original order; a single option requires no answer.
  A uniform modifier preserves the order. `diceRolled` contains only retained
  natural and modified results, their signed total, and whether the two
  retained results match (706.1–2, 706.5–6).
- Optional `table` rows compare the **sum** to inclusive `min` and optional
  `max` (i64); omit `max` for an open upper end. Ranges must be ascending and
  disjoint. A gap runs no row. Optional `doubles` effects require two retained
  dice and run after the row on a match. A row with `again:true` consumes
  another round with the same settings. Missing or unused rounds are illegal
  unless the game already ended (706.3–4).
- `{"type":"planar"}` returns `unsupported` (706.7), not a numeric roll.

## Boundaries

This subset does not implement Planechase, dedicated roll/flip triggers,
stored results (706.8), paid or competing modifiers, wins assigned to another
player, or fresh draws for reused abilities. Nonempty branches on targeted
frames return `unsupported` rather than rechecking targets mid-resolution
(608.2b). Use untargeted frames for these instructions.

Results mark the staged transaction irreversible for mana-retention handling.
Normal action rollback still applies on errors, missing decisions and
suspension. Repeated rounds consume fuel iteratively. More than eight active
random branch calls suspend at the representation limit, independent of fuel.
`src/judge_random.rs` specifies call matching, bounded face arithmetic and
the attained minimum in Verus; record ingestion, branch dispatch and replay
are Rust adapter behavior covered by `tests/judge_random.rs`, not a proof of
fairness or of the entire adjudication pipeline.
