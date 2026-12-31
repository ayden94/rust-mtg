# Characteristics and object state

A card's identity, characteristics and visibility answer different questions.
Use [`characteristics`](#characteristic-definitions) to inspect one object as
the judge. Use [`view`](setup.md#player-views) for a player.

| Change | What to track |
| --- | --- |
| [Cast a face-down card](#morph-actions) | The hand card, spell and permanent have distinct object IDs. |
| Turn the permanent face up | The timestamp changes. Its ID, counters and tapped status stay the same. |
| [Attach or transform](#attachments-protection-and-transformation) | An attachment names a current object or player. A self-transform also checks the permanent's transformation count. |
| [Attack a battle](#battle-protectors) | Attack its object ID. Its protector, not necessarily its controller, can block. |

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
`subtypes` (CR 707.2, 707.9d). The ordinary `copy` resolver copies all fields
unless its `exceptions` object says otherwise:

```json
{"type":"copy","subject":{"object":7},"from":{"object":3},
 "exceptions":{"retainName":true,"power":7,"addTypes":["enchantment"],
               "addSubtypes":["Rogue"],"grant":["flying"]}}
```

This effect snapshots a battlefield original at resolution, not its counters,
temporary adjustments or layer-6 grants. The recipient keeps its copiable name,
becomes 7 power, and gains the named types and flying as **copiable** values.
Later copies inherit those exceptions (CR 613.2a–c, 707.9a–d).

* Set `name`, `colors`, `power` or `toughness`, or retain the recipient's
  corresponding value with `retainName`, `retainColors`, `retainPower` or
  `retainToughness`. Setting and retaining the same field is illegal.
* `legendary` is a boolean. `types` and `subtypes` replace lists; `addTypes`
  and `addSubtypes` extend them. New subtypes must fit the resulting types.
  Replacing subtypes drops subtype definitions; adding them preserves those
  definitions, including changeling.
* `withoutAbilities:true` strips the copied face's abilities, including
  definitions, morph, protection, mana abilities and triggers. Then `grant`
  adds keywords, `addAbilities` adds activated abilities and `addTriggers`
  adds triggers. Later layers still apply. This is not a layer-6 ability loss.

This is a battlefield copy effect, not an entry replacement. It does not
implement conditional exceptions, superseded entry bonuses or linked entry
triggers (CR 707.9e–g).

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

### Split cards and merged permanents

For an instant/sorcery split card, `front` is the left half and `split` is
the right half. Both are ordinary face descriptors, not separate objects or
a `back`. For example, put this object in an `adjudicate` snapshot:

```json
{"id":1,"card":17,"owner":0,"zone":"hand",
 "front":{"name":"First","types":["sorcery"],"colors":[1],"manaValue":2,
          "spell":{"cost":{"generic":2}}},
 "split":{"name":"Second","types":["instant"],"colors":[3],"manaValue":1,
          "spell":{"cost":{"generic":1}}}}
```

Send `{"actor":0,"action":{"type":"cast","card":1,"proposal":{"half":"right","payment":[1,0,0,0,0,0]}}}`
to cast the instant. Use `"left"` for the sorcery. For single-half casts
the half is required
before timing, targets and payment are checked. Only the selected face
appears in the stack characteristics; the trusted state retains both.
Outside the stack `characteristics.face` includes `names` and `halves`
in left-to-right order, combined types, colors, abilities and summed
`manaValue`. `name` remains the left name for compatibility. Use the
individual `halves` for spell costs, not a combined casting proposal.
`setup` accepts the same face pair; a search filter such as `{"name":"Second"}`
matches either name. Draw and discard move just one card (CR 709.1–4c).
Colors and mana values are supplied by the host, not parsed from symbols.
For a fused spell, use the [two-half profile](origin23.md) instead.
This does not describe shared-type-line Rooms or casting copies of cards.

For mutate, add e.g. `"mutate":{"generic":1}` to a creature face alongside
its regular `spell` profile. Cast with `"proposal":{"mutate":true,
"targets":[{"object":1}],"payment":[1,0,0,0,0,0]}`. The non-Human creature
must have the same **owner**, not necessarily the same controller. If it
is no longer a legal target at resolution, the spell enters normally.
Otherwise the resolving command's `choices` selects `0` (top) or `1`
(bottom) for the spell controller. The host retains its ID, control,
status and counters. The spell ID retires. The resulting permanent
observes `mutates`, not `enters` (CR 702.140a–e, 731.2–2d).

`card`, `front` and `token` describe the top component. The rest are
`status.merged.under` in order, each with `card`, `front` and optional
`token`, **no** independent object ID. `status.merged.timestamp` orders
the layer-1a effect. Copies get the top characteristics plus component
abilities, not the physical pieces, counters or later buffs (CR 613.2a,
707.2). As elsewhere, use `evaluated` rather than raw `front` for play.

One departure produces one `leaves` occurrence and, for graveyard movement,
one `dies` occurrence. `separated.successors` in event details lists the new
IDs in component order. Choose graveyard/library order top first as owner,
or exile timestamp order earliest first as exiler, indexing the remaining
pieces each time. The last piece is automatic. A trigger's `move` with
`"subject":"related"` follows the still-current public successors together;
it does not track through a second move. The effect
`{"type":"blink","subject":{"object":1}}` exiles a permanent and returns
its cards together under their owners' control. Tokens do not return.
Only share `view`, never private choices or the trusted event log (CR
400.7e,j; 603.6c; 731.3–3c).

Scope: face-up, single-faced, noncommander components and ordinary
creature spell profiles. No face-down pile, flip or double-faced component,
spell-copy merge, transfer of arbitrary spell modifiers, card-only zone
replacement, or simultaneous entry replacements. Conflicting singleton
abilities and non-`move` instructions requiring multiple related objects
stop as unsupported. [CLI tests](../tests/judge_objects21.rs) cover the
transactions. [Verus](../src/judge_objects21.rs) checks half selection,
host identity and eligibility, successive IDs and trigger-reference
matching; Rust supplies layer facts, ordering, allocation and event dispatch.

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
before `castMorph` and `turnUp`. Casting uses creature timing and costs three generic,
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

`turnUp` remains mana-only: nonmana costs return `unsupported`. Use
`turnUpPaid` for the full fixed `Cost`. For example, with
`"morph":{"life":2,"discard":1,"special":[{"type":"sacrifice","kind":"creature"}]}`,
discard card 4 and sacrifice creature 3:

```json
{"actor":0,"action":{"type":"face","instruction":{"kind":"turnUpPaid",
 "object":1,"payment":[0,0,0,0,0,0],"discard":[4],"specialObjects":[3],
 "paymentOrder":[1,2,3,0]}}}
```

The judge shows the projected cost before paying it, while the permanent is
still face down. `manaSources`, `discard`, `specialObjects` and `paymentOrder`
follow the [shared payment rules](decisions.md#paying-selected-costs-and-reversing-an-illegal-play).
The default here is zero mana (index 1), life (2), discard (3), then
sacrifice (0). Mill batches go last. The permanent being turned up cannot
itself be sacrificed. An illegal payment reverses ordinary costs, retaining
completed mills and eligible `keepMana` activations; replay missing `choices`
from the checkpoint. No spell or ability goes on the stack for the action.

The [Verus kernels](../src/judge_turnup21.rs) check preservation of the
turning object's ID in the planned sacrifices and per-stat copy selection
and exclusion. Constructing the plan and applying layered snapshots are
covered by [CLI tests](../tests/judge_turnup21.rs), not those proofs.

Scope: ordinary morph, hand or eligible commander casting. Use the
[disguise casting profile](origin23.md) or [manifest and cloak instructions](actions.md#manifest-cloak-manifest-dread-and-discover)
for other routes. No X choice, megamorph, additional morph permissions,
turn-up-specific triggers or reveal history for departures to hidden zones.
`tests/judge_faces.rs` exercises both operations through the stdin CLI.

## Attachments, protection and transformation

The examples below are face fragments, not complete requests.
`status.attachedTo` is a **current object ID** (a number, not a physical
card reference) or `{"player":1}`. The attachment itself must be on the
battlefield. An attempt to attach to an illegal host leaves any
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

Permanent restrictions are `permanent`, `creature`, `ownCreature`,
`opposingCreature` (another controller), `artifact` and `land`. For other
hosts, use one target and the corresponding spell profile:

| `enchant` | `spell.targetKind` | Example `proposal.targets` |
| --- | --- | --- |
| `player` or `opponent` | `player` or `opponent` respectively | `[{"player":1}]` |
| `graveyardCard` or `graveyardCreature` | `graveyardCard` | `[{"object":8}]` |
| `spell` | `spell` | `[{"object":9}]` |

The judge rechecks the restriction at resolution. Non-spell entry chooses
among legal hosts without targeting (CR 303.4a,f, 702.5d). Use the subject
`"enchanted"` for the current host of the ability source. A zone change
retires the old link, even when the same physical card returns; a departing
player also loses their links. State checks bury illegal Auras and detach
illegal Equipment and Fortifications. `view` uses public object indices
instead of private IDs. Multiple enchant clauses, missing source history,
and no legal host or changed legality during entry are not inferred. The
latter entry cases stop as `unsupported` rather than simulating the
different card, token and stack fallbacks in CR 303.4g,i.

### Protection

Set `protection` on a face to a list of source qualities, for example
`[{"color":3},{"type":"artifact"}]`. `subtype`, `colorless` and `everything`
are also available. `players[i].protection` takes the same list. Matching
protection applies to targets, blocking, prevention and attachments.

For an Aura granting protection to the enchanted creature, add e.g.
`"grantsProtection":{"quality":{"color":3},"except":"thisAura"}` to
its face. `thisAura` and `allAuras` preserve only the specified existing
links (CR 702.16n). `alreadyAttached` captures matching items, including
the granting Aura if it matches, at attachment time (CR 702.16p).
Preserve `status.exemptAttachments` on that Aura across requests; an
import without this history is unsupported. A detached item cannot use
its former exemption to reattach. Exceptions never waive another grant,
targeting restrictions or damage prevention. This is a fixed-quality
creature grant, not a general continuous-effect program: do not use it
for changing grant text, ability-layer dependencies, protection **from**
a named player or unpreventable damage.

### Battle protectors

For an existing Siege controlled by seat 0 and protected by seat 1:

```json
{"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield",
 "front":{"types":["battle"],"subtypes":["Siege"],"defense":4},
 "status":{"defense":3,"protector":1}}
```

`front.defense` is printed; `status.defense` counts current counters.
Entry chooses an opponent for a Siege and the controller for an untyped
battle. A missing protector waits until the attack ends. A live protector
who becomes ineligible is replaced immediately, removing the battle from
combat. Without an eligible choice the battle goes to the graveyard. Protector
identity is not copied. Attack `{"object":2}` even as its controller,
but never as its protector. `combat.defenders` records the defending
seat per attacker; its abilities can use `"defendingPlayer"`. The seat
can still block after the battle leaves combat, but unblocked damage is
not redirected to the seat. If the protector leaves, repair waits for
the attack to end (CR 310.9–11, 506.4c, 704.5x–y).

At zero defense only a Siege with a pending trigger survives. For
imported stack frames distinguish such a trigger with `battleTrigger:true`;
an activation is not a trigger. Removing a Siege's last defense counter
by damage stops the action as `unsupported` (CR 310.12b): the intrinsic
exile and optional free transformed cast are not implemented. The model
does not infer dual battle/planeswalker combat history or arbitrary
protector-changing instructions.

[`tests/judge_link21.rs`](../tests/judge_link21.rs) exercises these paths.
[`judge_link21`](../src/judge_link21.rs) checks the nonpermanent link,
per-grant exception, protector eligibility and zero-defense predicates.
Gathering host restrictions, snapshots, trigger provenance, choices and
combat history remains Rust adapter work.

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
