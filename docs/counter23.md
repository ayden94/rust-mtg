# Counter keyword profiles (v8)

Run `cargo run --locked --offline --bin rust-mtg` with this stdin. Player 0
casts a creature with Riot and Sunburst, spends two colors, and declines
the Riot counter on resolution. The evaluated result is a hasty 3/3.

```json
{
  "version":8,"operation":"adjudicate",
  "state":{"players":[{"life":20,"mana":[1,1,0,0,0,0]},{"life":20}],
    "turn":2,"active":0,"priority":0,"nextId":2,
    "objects":[{"id":1,"card":1,"zone":"hand","owner":0,
      "front":{"types":["creature"],"power":1,"toughness":1,
        "spell":{"cost":{"generic":2}},
        "counter23":[{"kind":"riot"},{"kind":"sunburst"}]}}]},
  "actions":[
    {"actor":0,"action":{"type":"cast","card":1,"proposal":{"payment":[1,1,0,0,0,0]}}},
    {"actor":0,"action":{"type":"pass"}},
    {"actor":1,"choices":[0],"action":{"type":"pass"}}
  ]
}
```

## Face vocabulary

`counter23` is an ordered array of `{kind,...}` descriptors. Repeated
instances are independent except redundant Read Ahead. See the
[per-heading tests and limits](../rules/abilities702.tsv).

* `cumulativeUpkeep` and `echo` take `cost` with `life`, `generic` and/or
  `required` (WUBRGC). Float mana before resolution. Choose whether to pay,
  then select generic lanes when ambiguous. Unaffordable means sacrifice;
  nonmana selections other than life stop as unsupported.
* `fading`, `amplify`, `modular`, `graft`, `devour`, `tribute`, `fabricate`
  and `backup` take `n`. `vanishing` without `n` has no initial counters.
  `bloodthirst` without `n` uses total damage. Devour's optional `quality`
  replaces creature with one card type. Amplify and Devour offer stop,
  then eligible IDs in snapshot order, without repeats.
* For `tribute`, choose an opponent in APNAP order, then that opponent
  decides. Optional `unpaid` is an effect list for a separate trigger.
  `backup.below` lists printed keywords below the ability, including them
  on the source. Other printed keywords go in `front.keywords`.
* `impending` takes `n` and a zero-based `alternative` into
  `front.spell.alternatives`; choose it via `proposal.alternative`.
  `ravenous` reads the paid spell's `variable` announcement. `sunburst`
  and `increment` use the validated mana debit, not mana value.
* `readAhead` requires subtype `Saga` and `chapters`, an array of untargeted
  effect lists starting with I. A chapter choice index of zero means I.
  The final state check waits for all pending chapter abilities.
* `persist`, `undying`, `unleash`, `evolve`, `riot` take no additional fields.
  Binary options use decline/accept; declining Fabricate makes Servos.
  Targets and APNAP choices use the shared v8 stack. Replay the entire
  uncommitted command on `choiceRequired`.

## Boundary

Trusted snapshots include `players[].counter23` (actual damage taken this
turn), `status.counter23` (age, fade, charge, lore, `echoDue` since entry
or control change, cast facts, devoured count, tribute choices and Saga entry
turn) and `stack[].counter23` / `waiting[].counter23` (trigger payloads).
These are engine history, not player commands. Return checkpoints unchanged.
Existing plus, minus and time fields remain authoritative. Imported boards
must supply prior history; reachability and printed ordering are not inferred.

A stack or waiting frame may carry a `cast23` trigger or a `counter23`
trigger, never both. A spell frame, including one saved inside a pending
copy, carries neither. An ordinary spell copy can use the original X for
Ravenous, but does not trigger Increment or contribute mana to Sunburst.
An Offspring token has no spell X; it still gets its own Riot choice and
Fabricate trigger. `judge_cast_counter23` exercises these boundaries across
serialized v8 checkpoints.

Entry profiles run in descriptor order after registered entry replacements.
This does not model arbitrary interleaving, prospective layer dependencies,
all simultaneous non-token arrivals, merged returns or limited-range trigger
participation. Use `batchChoices:true` for simultaneous token choices.
Graveyard decisions and reveal effects are limited to shared v8 procedures.
The engine does not parse Oracle text.

`src/judge_counter23.rs` verifies checked multiplication, colored-lane count,
signed-stat comparison with unsigned spending, and chapter crossing with
entry-turn suppression. Rust selects inputs, validates and debits costs,
tracks identities, applies replacements, collects triggers, asks choices,
executes effects and SBAs, serializes and rolls back. These adapters and
human decisions are outside the proofs. Run
`cargo test --locked --offline --test judge_counter23` for CLI evidence.
