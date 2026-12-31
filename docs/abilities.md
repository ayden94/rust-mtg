# Keyword abilities

The [CR 702 ledger](../rules/abilities702.tsv) links each listed heading to
one CLI test. Read the test for the actual assertion and the last column
for its scope. The 195 headings share 189 test cases. `702.1` introduces
the notation and is not itself a keyword. The 574 clause letters identify
the pinned text, not a claim that every exception has been implemented.

```sh
cargo test --locked --offline --test abilities702
```

The check runs the named cases and looks for their recorded events on
successful responses. `!reason` also requires an illegal action with that
reason in the same test. The tags alone do not establish correctness:
for example, the flying and menace case rejects both an ineligible second
blocker and a lone eligible blocker before accepting a pair with reach.

## Choosing an input

Use one version 8 checkpoint for all of the following. The engine does not
derive an ability program from the English heading in the ledger.

| Decision | Profile and worked example |
| --- | --- |
| Can I attack or block, and what happens on damage? | [Evasion, declaration, attack and damage triggers](battle23.md) |
| Which costs may be combined? | [Alternative and additional costs, reductions and substitutions](price23.md) |
| Can I cast this card in this zone? | [Graveyard and exile access, split and face-down spells](origin23.md) |
| How does a permanent enter, age or return? | [Counter and upkeep abilities](counter23.md) |
| What do I activate, and which object pays? | [Costs, attachments and activations outside the battlefield](active23.md) |
| Do I get a cast trigger or a copy? | [Casting, spell copies and linked triggers](cast23.md) |
| What characteristics and designations apply now? | [Traits, hidden choices, phasing and replacement effects](traits23.md) |
| Which identity survives a change of zone? | [Linked objects, attachments and token creation](links23.md) |

For example, Flashback takes the alternative-cost slot. A spell can still
pay Buyback, but the resulting move off the stack goes to exile rather
than to hand. A replicated Ravenous spell retains the announced X, not
the mana spent on the original. An Offspring token makes its own Riot
choice. If a bestowed Aura phases in after its host left, it returns as
a creature without generating a new detachment event.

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
