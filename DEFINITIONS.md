# v8 · Characteristic-defining abilities

`Face.definitions` is optional. It describes unconditional abilities of
that face, including printed, token-created and copied abilities, not
arbitrary grants or an instruction to change a target. The host supplies
authentic card data. CR 604.3 and 604.3a cover **subtypes**, not arbitrary
card types. The same formulas work in every represented zone (CR 113.6a).

Trusted hosts can ask for one current face without granting priority or
running state-based actions:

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

## Vocabulary

* `stats` has a `power` formula, a `toughness` formula, or both. Each is
  `base × multiplier + offset` (defaults 1 and 0). `base` can be `"life"`,
  `"unknown"`, `{"constant":3}`, `{"permanents":query}`, `{"colors":query}`
  (distinct colors), `{"cards":cards}` or `{"cardTypes":cards}` (distinct
  card types). Only a genuinely unavailable operand is `"unknown"`; it
  contributes zero before arithmetic (CR 208.2a). Overflow suspends.
* `colors` sets `colors` to a list of lanes 0–4; `[]` models devoid
  (CR 702.114a). `colorsOf` sets the union of colors from `permanents:query`.
* `subtypes` adds compatible `subtypes`; `changeling` adds every creature
  type (CR 702.73a). `creatureTypesOf` adds the creature types found on
  `permanents:query`. Use canonical subtype spellings.
* A `query` is e.g. `{"scope":"you","other":true,"selector":{"subtype":"Cat"}}`.
  It reads the current battlefield layer. `selector` uses the existing
  layer vocabulary and defaults to `"all"`. A `cards` query has `zone`
  (`graveyard`, `command`, `exile`) and optional `type` instead of a selector.
  Hand and library support counts only, never characteristic filters.
  Tokens are not cards. Both query forms default to `other:false` and
  `scope:"all"`; `"you"` and `"opponents"` use the current controller
  or, for uncontrolled cards, owner (CR 109.5).

## Order and boundaries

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

Registered layers remain battlefield-only. Inspection rejects layers
explicitly naming the inspected nonbattlefield card rather than pretending
to apply them. The model does not infer outside-game objects, parse rules
text, model conditional setters as CDAs, or consult other objects’ P/T.
The Verus kernels in `src/judge_definitions.rs` check arithmetic, per-stat
precedence and joint ability exclusion. The Rust scheduler, query selection,
serialization and authenticity of supplied faces are outside those proofs.
