# v8 morph actions

In a trusted `adjudicate` snapshot, put a `morph` cost on a card's `front`.
For example, `"morph":{"required":[0,0,0,0,1,0],"generic":1}` specifies one
green plus one generic. `{}` means zero; a missing or null cost means no morph.
This is independent of `spell.cost`.

Example commands for card object 1 with `nextId:10`, two players, and no
other spells, triggers or ID allocations:

```json
[
  {"actor":0,"action":{"type":"face","instruction":{"kind":"castMorph","card":1,"payment":[3,0,0,0,0,0]}}},
  {"actor":0,"action":{"type":"pass"}},
  {"actor":1,"action":{"type":"pass"}},
  {"actor":0,"action":{"type":"face","instruction":{"kind":"turnUp","object":11,"payment":[0,0,0,0,1,1]}}}
]
```

Payments use the player's existing pool in WUBRGC order. Activate mana sources
before these commands. Casting uses creature timing and costs three generic,
plus applicable command-zone tax. It creates a spell (10), then a new permanent
(11) on resolution. Neither the hidden spell program nor its entry abilities
run. The trusted snapshot retains the printed card. Give players only their
`view` projection, never the adjudication response. The controller can inspect
the front; other players normally see an anonymous 2/2 (CR 702.37a,c; 708.2–5).

Turning up requires priority, not an empty stack. Current control is checked
while face down; the cost comes from the projected face-up permanent, including
copy and ability effects. Payment must be exact. Turning up changes the timestamp
but not the object ID, counters or tapped status. It does not cause another
entry (CR 116.2b, 613.7f, 702.37e, 708.8, 708.10). The Verus kernel checks
the controller, priority, orientation, cost and payment predicates and timestamp
transition; it does not verify the projection, JSON adapter or zone engine.

Scope: ordinary morph, hand or eligible commander casting, and fixed mana-only
turn-up costs. Nonmana turn-up costs return `unsupported`. No X choice,
megamorph, disguise, manifest/cloak procedures, additional casting permissions,
turn-up-specific triggers or reveal history for departures to hidden zones.
`tests/judge_faces.rs` exercises both operations through the stdin CLI.
