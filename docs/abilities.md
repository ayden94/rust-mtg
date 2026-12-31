# Keyword abilities

The [CR 702 ledger](../rules/abilities702.tsv) links each listed heading to
one CLI test. Read the test for the actual assertion and the last column
for its scope. The first slice covers 25 of 195 headings. `702.1` introduces
the notation and is not itself a keyword. The clause letters identify the
pinned text, not a claim that every exception has been implemented.

```sh
cargo test --locked --offline --test abilities702
```

The check runs the named cases and looks for their recorded events on
successful responses. `!reason` also requires an illegal action with that
reason in the same test. The tags alone do not establish correctness:
for example, the flying and menace case rejects both an ineligible second
blocker and a lone eligible blocker before accepting a pair with reach.

## Who can be targeted?

`players[p].shroud` prevents anyone from targeting player `p`.
`players[p].hexproof` only stops opponents, including when a spell is
retargeted. These are optional Boolean facts about the current state.
Teammates are not opponents. Neither ability prevents an untargeted effect.

On a permanent, `front.keywords` accepts `shroud` and `hexproof`.
`front.hexproofFrom` instead lists source qualities. For example, the
opposing creature below cannot be targeted by a red spell, even though
the spell is an instant rather than a sorcery. The result is `illegal`,
`reason: "illegalTarget"`, with no move or payment. Change the spell's
colors to `[1]` and the cast succeeds.

```json
{
  "version":8, "operation":"adjudicate",
  "state":{
    "players":[{"life":20},{"life":20}], "active":0, "priority":0, "turn":2, "nextId":10,
    "objects":[
      {"id":1,"card":1,"owner":0,"zone":"hand","front":{
        "types":["instant"],"colors":[3],
        "spell":{"cost":{},"minTargets":1,"maxTargets":1,"targetKind":"creature",
          "effects":[{"type":"tap","subject":{"target":0}}]}}},
      {"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield","front":{
        "types":["creature"],"power":2,"toughness":2,
        "hexproofFrom":[{"type":"sorcery"},{"color":3}]}}
    ]
  },
  "actions":[{"actor":0,"action":{"type":"cast","card":1,"proposal":{"targets":[{"object":2}]}}}]
}
```

The alternatives are `{"color":3}`, `{"type":"instant"}`,
`{"subtype":"Wizard"}`, `"colorless"` and `"everything"`. A single
match suffices. An ability uses its source's evaluated face or its last
known face after departure. If the match needs missing source information,
the engine stops with `unsupported` rather than assuming the target is legal.
The selector `{"keyword":"hexproof"}` finds any variant; the modification
`{"remove":"hexproof"}` removes all of them. These are targeting rules,
not [protection](objects.md#attachments-protection-and-transformation):
they neither prevent damage nor break existing attachments.

The profile does not infer arbitrary printed qualities, permissions to
ignore another object's hexproof, or continuous grants to players.
