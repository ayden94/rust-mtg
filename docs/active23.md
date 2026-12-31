# Activated keywords, Storied and Beam me up

Feed this JSON to `rust-mtg` on stdin. The first command pays one white
mana and discards card 1; the two passes resolve cycling and draw card 2.

```json
{"version":8,"operation":"adjudicate",
 "state":{"players":[{"life":20,"mana":[1,0,0,0,0,0]},{"life":20}],
  "turn":2,"active":0,"priority":0,"nextId":3,"objects":[
   {"id":1,"card":1,"owner":0,"zone":"hand",
    "front":{"abilities":[{"active23":"cycling","cost":{"generic":1}}]}},
   {"id":2,"card":2,"owner":0,"zone":"library","front":{"types":["land"]}}]},
 "actions":[{"actor":0,"action":{"type":"activate","source":1,"ability":0,
             "proposal":{"payment":[1,0,0,0,0,0]}}},
            {"actor":0,"action":{"type":"pass"}},
            {"actor":1,"action":{"type":"pass"}}]}
```

## Input

`front.abilities[i].active23` is the printed profile. Use ordinary `cost`
for the printed price (`{}` for zero); the engine adds mandatory payments.
Do not repeat the intrinsic effects or targets in the ability. Forecast and
Exhaust wrap ordinary cost, targeting and effect programs. The activation
uses the normal `proposal`, including mana, additional costs and targets.
The following choices belong to **proposal.active23**, not the face.

| Profile | Proposal or resolution choice |
| --- | --- |
| `cycling`, `forecast`, `levelUp`, `outlast`, `embalm`, `eternalize`, `encore`, `exhaust` | No extra proposal; Forecast requires owner upkeep. |
| `transmute`, `transfigure`, `{"typecycling":[{"type":"land"}]}` | `{"shuffle":[1,0]}` for two library cards at resolution. As in CR 701 search, supply the full permutation before removing the chosen card. Replay `choices` on the resolving pass: null means fail to find. |
| `auraSwap` | At resolution choose null to decline or one of the offered Aura IDs by index. |
| `fortify`, `{"reinforce":2}`, `scavenge`, `reconfigure` | One normal `targets` object. For reconfigure’s second ability instead use `"detach"` without targets. |
| `{"crew":3}`, `{"saddle":3}`, `station` | `{"tap":[2,3]}`; station takes exactly one other creature. These taps aren't tap symbols. |
| `{"craft":[{"type":"artifact"},{"subtype":"Cat"}]}` | `{"materials":[2,3]}` in requirement order; a requirement can also be `"legendary"`. |

Use `front.keywords` for `storied`, `cantCrew` and `cantBeBeamedUp`.
`players[i].cantCycle` bars both forms of cycling. Beam me up uses `cast`
with `front.active23: {"beamMeUp":{"generic":1}}` and
`proposal.active23: {"beam":2}` plus the mana payment. Its exile replacement
follows the spell incarnation, not a copy or the returned creature.

`cycled`, `cycledOrDiscarded`, `crews`, `saddles` and `becomesCrewed` use
ordinary triggers. Use `itself:true` for a card's own cycle trigger.
`enduringStory` and `beforeExhaust` are trigger condition kinds. The
`status.active23` history belongs to the object, not the printed copy.
Layer selectors accept `{"active23":{"levelAtLeast":2}}`,
`{"active23":{"chargeAtLeast":3}}`, `{"active23":"saddled"}` and
`{"active23":"embalmed"}`; supply the layer changes explicitly.
Station adds to `status.counter23.charge` through the normal counter
replacement path. The threshold reads the same charge counters as
Sunburst and proliferate, not a separate activation history.
Keep the entire returned checkpoint, including bound frame instructions,
when replaying a choice. Never accept player-authored frames or effects.

## Limits and evidence

[One row per heading](../rules/abilities702.tsv) gives the exact positive test
and residual limits. This uses the existing trusted snapshot, normal
payment ordering, disclosure reversal limits and host-supplied shuffle
record. An incompatible permutation after a library-size change requires
a corrected host record. Story acquisition is observed at trigger and
settlement boundaries; it does not implement Saga chapters. A Saga
remaining at state checks still stops at 704.5s. Encore sacrifices share
one delayed trigger but individual zone moves, not a simultaneous batch.
Printed text, subtype facts, ability indices, player answers, private
views and randomness are not derived or authenticated.

`src/judge_active23.rs` proves equivalence to an unbounded signed sum for
Crew/Saddle, exact checked counter addition with nonpositive power clamped
to zero, and monotone acquisition from a qualifying count. The Rust
adapter derives the inputs; neither that extraction nor triggers, layers,
payments, serialization, or rollback are part of these proofs.
Run `cargo test --locked --offline --test judge_active23` for the CLI
witnesses, generated interactions, and checkpoint replay cases.
