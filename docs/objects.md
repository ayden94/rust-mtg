# Characteristics and object state

A card's identity, characteristics and visibility answer different questions.
Use [`characteristics`](#characteristic-definitions) to inspect one object as
the judge. Use [`view`](setup.md#player-views) for a player.

| Change | What to track |
| --- | --- |
| [Cast a face-down card](#morph-actions) | The hand card, spell and permanent have distinct object IDs. |
| Turn the permanent face up | The timestamp changes. Its ID, counters and tapped status stay the same. |
| [Attach or transform](#attachments-protection-and-transformation) | An attachment names its current host ID. A self-transform also checks the permanent's transformation count. |

[Back to v8 operations](README.md#operations)

## Characteristic definitions

Send this complete request to inspect an exiled card. The query does not
advance priority or run state-based actions:

```json
{
  "version":8,"operation":"characteristics","object":1,
  "state":{"players":[{"life":17},{"life":12}],"active":0,"priority":0,
    "turn":1,"nextId":3,"objects":[
      {"id":1,"card":1,"owner":0,"zone":"exile","front":{
        "types":["creature"],"definitions":[
          {"kind":"colors","colors":[]},
          {"kind":"stats","power":{"base":{"cardTypes":{"zone":"graveyard"}}},
           "toughness":{"base":{"cardTypes":{"zone":"graveyard"}},"offset":1}}
        ]}},
      {"id":2,"card":2,"owner":1,"zone":"graveyard",
       "front":{"types":["artifact","creature"]}}
    ]}
}
```

The exiled card is colorless and 2/3. This query is **not a player
view**. It can inspect private cards. Only share `view` output. Face-down
spells and permanents use the existing anonymous 2/2 profile; face-down
exile has no characteristics (represented by an empty/default face).

### Define the face

`Face.definitions` describes unconditional abilities on a printed, token-created
or copied face. The host supplies the card data. These formulas work in every
represented zone (CR 113.6a). They do not grant abilities or change a target.
CR 604.3 and 604.3a cover subtypes, not arbitrary card types.

* `stats` has a `power` formula, a `toughness` formula, or both. Each is
  `base × multiplier + offset` (defaults 1 and 0). `base` can be `"life"`,
  `"unknown"`, `{"constant":3}`, `{"permanents":query}`, `{"colors":query}`
  (distinct colors), `{"cards":cards}` or `{"cardTypes":cards}` (distinct
  card types). Only a genuinely unavailable operand is `"unknown"`; it
  contributes zero before arithmetic (CR 208.2a). Overflow suspends.
* `{"greatestOtherPower":query}` and `{"greatestOtherToughness":query}`
  take the highest signed stat among **other battlefield creatures** matching
  the query. For example, `{"base":{"greatestOtherPower":{"scope":"you"}},"offset":1}`
  gives one more than the greatest eligible power, or one if none qualify.
  A negative maximum stays negative. These operands read the current layer
  7a, including earlier layers and prerequisite definitions, **not** later
  setters, counters, switches or a departed creature’s last known stats.
  The same rule applies when inspecting a card in exile or copying a formula
  as a permanent enters.
* `colors` sets `colors` to a list of lanes 0–4; `[]` models devoid
  (CR 702.114a). `colorsOf` sets the union of colors from `permanents:query`.
* `subtypes` adds compatible `subtypes`; `changeling` adds every creature
  type (CR 702.73a). `creatureTypesOf` adds the creature types found on
  `permanents:query`. Use canonical subtype spellings.
* A `query` is e.g. `{"scope":"you","other":true,"selector":{"subtype":"Cat"}}`.
  It reads the current battlefield layer. `selector` uses the existing
  layer vocabulary and defaults to `"all"`. `{"tapped":true}` selects tapped
  permanents and `{"token":false}` selects nontokens; combine them with `both`.
  Neither status is inherited from a copy's original. A `cards` query has `zone`
  (`graveyard`, `command`, `exile`) and optional `type` instead of a selector.
  Hand and library support counts only, never characteristic filters.
  Tokens are not cards. Both query forms default to `other:false` and
  `scope:"all"`; `"you"` and `"opponents"` use the current controller
  or, for uncontrolled cards, owner (CR 109.5).

### Apply copies before layers

Layer 1 copies formulas, not their evaluated values. In a `status.copy`
or `Modification::Copy` snapshot, `{"kind":"copyExcept","fixed":["power","colors"]}`
marks fields whose final copiable values are supplied by the snapshot.
Other names are `toughness` and `subtypes`. This metadata is consumed
before subsequent copies. Excluding either stat removes a joint ability
entirely; an additive subtype is supplied on the face **without** fixing
`subtypes` (CR 707.2, 707.9d). The ordinary `copy` resolver copies all fields.

Subtype and color definitions precede ordinary changes in layers 4 and 5.
Within each group, the evaluator recomputes dependencies by comparing
actual formula results after each hypothetical application, then uses
timestamp order for ties and cycles (CR 613.3, 613.8a–c). Supply resolved
timestamp order. Empty selections still define a value. Losing abilities
in layer 6 does not undo earlier layers, but prevents a later P/T formula.
Supply zero for an otherwise valueless printed stat. Formulas precede
legacy numeric `define`, then `set`, adjustments/counters and switching
(CR 613.4a–d). Overlapping face definitions are unsupported.

A `{"setPower":4}` or `{"setToughness":2}` change sets just one stat in
layer 7b. By contrast, `targetKind: {"creaturePowerAtMost":4}` tests a
battlefield creature’s **final** evaluated power, including setters, counters
and switches, at announcement and again when resolution starts (CR 601.2c,
608.2b). It does not relax shroud, hexproof, protection or range restrictions.

### Limits of the query

Registered layers remain battlefield-only. Inspection rejects layers
explicitly naming the inspected nonbattlefield card rather than pretending
to apply them. The model does not infer outside-game objects, parse rules
text, or model conditional setters as CDAs. The greatest-stat operands do
not model arbitrary stat references, last known values, or simultaneous
algebraic equations. Dependencies use actual changes to a definition's output
in the existing bounded scheduler; cycles use timestamp order, not iteration
to a fixed point (CR 613.8a–c).
The Verus kernels in `src/judge_definitions.rs` check arithmetic, per-stat
precedence and joint ability exclusion. The Rust scheduler, query selection,
serialization and authenticity of supplied faces are outside those proofs.
[`judge_formulas20::greatest`](../src/judge_formulas20.rs) proves the maximum
is an element of the selected layer-stat slice, bounds every element, and
is absent exactly for an empty slice. The Rust-to-slice selection is exercised
through the [M20 CLI tests](../tests/judge_formulas20.rs), not formally proved.

## Morph actions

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

### Pay for casting and turning face up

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

## Attachments, protection and transformation

The examples below are face fragments, not complete requests.
An attachment stores its host's **current object ID** in `status.attachedTo`.
It is not a physical card reference. The host and item must still be on
the battlefield. An attempt to attach to an illegal permanent leaves any
existing legal link intact; moving to another host assigns a fresh timestamp.

### Equipment and Aura hosts

An Equipment face with a restricted equip ability:

```json
{
  "types":["artifact"], "subtypes":["Equipment"],
  "abilities":[{
    "cost":{"generic":1}, "minTargets":1, "maxTargets":1,
    "targetKind":"creature",
    "effects":[{"type":"equip","quality":{"subtype":"Knight"}}]
  }]
}
```

Activate using `activate` with one creature target and the exact payment.
The optional quality and control are checked on activation and resolution.
Losing that quality or changing controller *after* attachment does not
make an otherwise legal Equipment link fall off. `attach` instead takes
`item` and `host` subjects for a direct instruction; `detach` takes `item`.

An Aura face:

```json
{
  "types":["enchantment"], "subtypes":["Aura"], "enchant":"creature",
  "spell":{"cost":{},"minTargets":1,"maxTargets":1,"targetKind":"creature"}
}
```

The supported restrictions are `permanent`, `creature`, `ownCreature`,
`opposingCreature`, `artifact` and `land`. A spell targets its host;
non-spell entry offers an explicit choice among modeled legal hosts.
State checks move an illegal Aura to the graveyard and detach illegal
equipment or fortifications. The model has no player, card-in-graveyard
or spell hosts. Unsupported entry cases return a stop, not a fabricated
host. `opposingCreature` means another controller in this subset.

### Protection

Set `protection` on a face to a list of source qualities, for example
`[{"color":3},{"type":"artifact"}]`. `subtype`, `colorless` and `everything`
are also available. Represented protection is consulted for targets,
blocking, prevention and attachments. No arbitrary protection clauses,
player protection or unpreventable-damage policy are inferred.

### Transformation history

The transform count belongs to the permanent, not the physical card.
An activated or triggered ability referring to its own source compares
that count to the count at stack placement. A delayed trigger captures
it when created. An intervening pair of transformations still invalidates
a stale self-transform. This is not a general implementation of conversion.

See `tests/judge_attachments.rs`. `judge_attachments` proves the typed link
predicate and timestamp transition. `judge_faces::next_transform` proves
checked epoch advancement with the history guard; registering the right
epoch and evaluating the source's characteristics remain Rust obligations.
