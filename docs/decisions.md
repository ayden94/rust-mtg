# Casting and combat decisions

[Casting](#modes-targets-and-permissions) fixes modes and targets in the
proposal. [Combat](#combat-declarations) checks the entire declaration, so
an individually legal attack or block can still fail as part of a group.
Both examples below are fragments for `adjudicate`, not standalone requests.

[Back to v8 operations](README.md#operations)

## Modes, targets and permissions

Put `selection` on `front.spell` or an entry in `front.abilities`. This spell
allows the caster to choose one or both modes:

```json
{
  "cost": {},
  "selection": {
    "minModes": 1, "maxModes": 2, "budget": 3,
    "modes": [
      {"weight": 1, "groups": [{"kind":"player","min":1,"max":1}],
       "effects": [{"type":"change","subject":{"target":0},"kind":"gainLife","amount":2}]},
      {"weight": 2, "cost": {"life":1}, "groups": [{"kind":"opponent","min":1,"max":1}],
       "effects": [{"type":"change","subject":{"target":0},"kind":"loseLife","amount":3}]}
    ]
  }
}
```

For actor 0, set `proposal` to
`{"selection":{"modes":[0,1]},"targets":[{"player":1},{"player":1}]}`.
The caster pays one life. Player 1 gains two life, then loses three on
resolution. The repeated target is legal because the modes use different
target groups.

### Bind modes and targets

By default, submit zero-based modes in the proposal, **not** command replay `choices`.
They resolve in printed order regardless of announcement order. Counts
default to zero; set both bounds for an exact count. `repeat:true` permits
multiple occurrences, each with its own cost, groups and effects. Optional
`budget` limits total weight (default weight one; 700.2a,c,d,h,i).

* One group per targeting phrase. Each uses an existing `TargetKind` and
  `min`/`max` (0–255, positive maximum). Supply flat `targets` in order:
  `selection.groups` first for common `ability.effects`, then each selected
  occurrence in printed order. `proposal.selection.counts` supplies one
  number per active variable-size group, none for fixed groups. Reuse is
  legal **between** groups, not within one (115.3). `{"target":i}` is local
  to that clause, counting every group's **maximum** slots. Unchosen slots
  omit their dependent effects; later slots never slide into them.
  Stack `targetGroups` stores a kind per actual position for 608.2b.

### Let an opponent choose modes

For cast or activation, put `"chooser":"opponent"` in the **ability's**
`selection` when the printed instruction gives an opponent the choice
(700.2e, 601.2b, 602.2b). Supply at least two printed modes. Omission or
`"chooser":"controller"` keeps the ordinary proposal above. The judge
trusts the supplied card text, cost conditions and game snapshot; the caller
must collect each reply from the indicated actor. A replay index is not
authentication. Do not supply `proposal.mode` or nonempty
`proposal.selection.modes` for an opponent choice.

1. If several live opponents qualify, the controller gets options such as
   `[{"chooser":1},{"chooser":3}]`, ordered to the left (increasing seats,
   wrapping at zero). Teammates are excluded. Use opponents in the
   controller's range, or only the closest opponent to the left if none
   are in range (102.3, 801.5c).
2. The designated opponent gets complete options such as
   `[{"modes":[0]},{"modes":[0,1]},{"modes":[1]}]`. Replay from the returned
   checkpoint with command `choices:[1,0]` to designate seat 3 then take
   mode 0 in these examples. Indices refer to **options**, not seats or
   printed modes. A singleton consumes no index. Preserve other choices in
   order, including later payment replacements. `modesChosen` records both
   seats and the result even for automatic choices.
3. The controller still supplies group counts, targets and exact payment
   for the chosen combination. The chooser's range does not restrict the
   mode's references (801.5b). Keep the same snapshot, alternative,
   additions and X throughout replay. The judge checks conditions, weight,
   repeats, distinct legal targets per active group minimum and combined
   cost affordability, including available one-mana tap sources, **not**
   just the submitted targets or payment. Invalid final proposals still
   fail the ordinary casting checks. An empty option set is illegal.

The search is fuel-bounded and suspends above 65,536 stored mode indices
(an empty option counts as one). No external Aura spell modes, special-cost search, arbitrary
eligible subsets or delegation of target selection. The
[eligibility proof](../src/judge_mode19.rs) checks local preference and
leftmost fallback given ordered opponent and range facts. Deriving facts,
enumerating combinations and replay are Rust behavior covered by the
[chooser CLI tests](../tests/judge_mode19.rs).

### Divide an effect within a group

Put `divide` on the target group. For example, this phrase deals four
damage divided between two different players:

```json
{"kind":"player","min":2,"max":2,"divide":{"kind":"damage","amount":4}}
```

For two occurrences of this mode, the caster can submit
`"selection":{"modes":[0,0],"divisions":[[1,3],[2,2]]}`. Each nonempty
dividing group consumes one vector in binding order. An omitted group
consumes none. The engine rejects extra vectors, zero shares, wrong counts
and incorrect totals (601.2d). `[1,2]` and `[2,3]` are both invalid even
though their combined total is eight.

Each division runs before its clause's other effects. Targets that become
illegal lose their shares without redistribution. A legal target change
preserves amounts by slot (115.7f). Imported `groupDistribution` instructions
must span exactly one group, including the final slot. The bound instruction
belongs directly to the stack frame. Nested copies in optional and random
branches are invalid, even if the branch would not execute. See the
[combined choice and resolution tests](../tests/judge_groups19.rs).

### Check costs and permissions

* A mode, group or permission may have a `condition` combining `alternative`
  (index), `additional` (all listed indices), `minX`, `yourTurn` and `zone`
  (origin). A failed condition disables a group or disallows a mode/grant.
  `selection.alternativeConditions` and `additionalConditions`, when
  nonempty, parallel the ability's respective cost arrays. `{}` is unrestricted.
  One alternative replaces the base; each mode cost joins mandatory and
  elected additions before increases and reductions (118.9d, 601.2f, 601.4).
  Selection alternatives are fixed, without X (107.3b).
* `state.permissions` accepts e.g. `{"actor":0,"object":9,"zone":"exile","flash":true,"condition":{"alternative":0}}`.
  This grants casting of that exact incarnation, even if owned by another
  player. `turn` optionally limits the grant to that turn number.
  `timingOnly:true` adds flash without granting zone access. Priority,
  `cantCast` and `sorceryOnly` still apply (601.3). For activations,
  `selection.activationZones` replaces the battlefield default. Owners may
  activate from hand (reveal event), graveyard, exile or command (113.6b,
  602.2a). No library activation.
* Restrict a permission to `spellType`, `manaValueParity` (`odd` or `even`)
  or a battlefield `source` ID. Parity uses the supplied base value plus one
  announced X for a variable spell. The caller supplies the face; this does
  not derive multiple printed X symbols. A matching `prohibit:true` overrides
  all grants, including ordinary access from hand. A face-down exiled card
  also needs `mayLook:true` on a live permission for the actor and object.
* A resolving `{"type":"permitCast","subject":{"object":9},"flash":true,"thisTurn":true}`
  grants its controller access to that incarnation in exile, graveyard or
  hand. Moving the card to a new ID ends that access. Omit `thisTurn` to
  keep the grant across turns. This instruction cannot reveal a face-down card.

### Unsupported combinations

Do not mix `selection` with legacy mode, target or division declarations.
Direct subject effects, fight, copy, attach/detach, retarget, skip and nested optional
effects bind locally; other instruction families return `unsupported` when
selected. No triggered modes, other external mode choosers, copying
stack frames or inferring permissions from raw card text.
The [Verus kernels](../src/judge_modes.rs) cover bounds, eligibility predicates,
ordered occurrence and weight checks, disjoint target keys and group
membership. Sorting, binding and dispatch are Rust adapter behavior covered
by the [CLI regressions](../tests/judge_modes.rs).

## Combat declarations

Use `state.combatRules` to supply restrictions and requirements for
`attack`, `block` and `assign` without changing those commands. IDs denote **object incarnations**, not physical
cards. A restriction does not follow a creature across a zone change.

| Example | Declaration check |
| --- | --- |
| `{"kind":"attackerLimit","player":0,"maximum":1}` | At most one of that player's creatures can attack. Multiple limits use the smallest. |
| `{"kind":"cantAttackAlone","attacker":12}` | Object 12 cannot be the sole declared attacker. |
| `{"kind":"cantBlockAttacker","blocker":21,"attacker":12}` | Object 21 cannot block object 12. |
| `{"kind":"mustBlockAttacker","blocker":21,"attacker":12}` | One requirement to pair 21 with 12, if feasible. Repeated requirements count separately. |

### Check the whole declaration

Restrictions are absolute. The declaration must satisfy the largest
feasible **number** of requirements, not a particular preferred set
(508.1c–d, 509.1b–c). Attack capacity, companions and reachable opponents
matter. Each defender's blocks are checked separately. Menace, evasion,
protection, generic `mustBlock`, and specific requirements interact. A
fuel-bounded search checks competing menace assignments when simpler
bounds do not decide legality. Exhaustion suspends the command and
preserves its checkpoint; it does not make the proposed blocks illegal.

### When a planeswalker leaves combat

`combat.defenders` records the defending seat by attacker ID for declared
attacks on planeswalkers. If the planeswalker leaves before blockers,
its former controller can still block; even ordinary trample does not
redirect damage to that player (506.4c, 702.19f). Without a known former
seat an imported position can still return `unsupported`. The seat is
history for ordinary trample. [Trample over planeswalkers](combat24.md)
uses it to identify the recipient of excess damage. A departed battle's
protector is not that recipient. Direct player attacks need no history entry.

`judge_defenders.rs` specifies the generic required-attack count from
supplied capacities and the group-size predicate used for attack groups
and menace. The Rust scheduler, extraction of those inputs and search of
block assignments are outside that proof. [Combat profiles](combat24.md)
describe supported attack and block costs, multi-block permission and
battle protectors. The engine does not interpret arbitrary card text.

## Paying selected costs and reversing an illegal play

`cast` and `activate` accept `special` on each cost, including alternatives,
mandatory additions, mode costs and elected additions (118.8–9, 602.2b).
For example, with one mana already available in the first lane:

```json
{
  "cost": {"generic":1, "special":[{"type":"mill","count":1}]},
  "additional": [{"special":[
    {"type":"tap","kind":"creature"},
    {"type":"sacrifice","kind":"creature"},
    {"type":"exileGraveyard","kind":"artifact"}
  ]}]
}
```

Use `proposal` `{"additional":[0],"specialObjects":[3,3,4],"payment":[1,0,0,0,0,0],"paymentOrder":[1,3,4,2,0]}`.
This taps creature 3, exiles artifact card 4 from the payer's graveyard,
pays mana, sacrifices 3 to its owner's graveyard and finally mills one.
Omit `kind` for any permanent or graveyard card respectively. These are
payments, not targets. The payer must control the permanent when paying;
an untapped creature can pay this tap cost even if it couldn't pay the
source's `tap:true` symbol (107.5, 302.6). Repeat a descriptor for another
individual payment. The same tap or sacrifice cannot be paid twice.

* `specialObjects` lists current object IDs in locked descriptor order,
  skipping mills: base **or** alternative, mandatory, modes in printed
  order, then `additional` in proposal order. Reordering payments does
  not rebind IDs. Each move retires the old ID (400.7).
* Optional `paymentOrder` is a permutation of zero-based component
  indices: all `special` entries first, then mana (including zero), then
  nonzero life, source tap, source sacrifice and discard if present.
  Without it, the engine pays those legacy components first, then
  non-mill descriptors, then mills. `manaSources` always activate before
  payment. No ordinary payment may follow a mill (601.2g–h). The limit
  is 256 components, including the mana slot.
* A mill cost requires its full count (701.17b). For multiple cards in
  one batch, answer `choices` for graveyard order, top first (404.3).
  If a later payment fails, `committed` excludes the failed play. The
  returned state retains **completed** mills and only independently
  activated `keepMana` sources. The spell, ordinary costs, triggers and
  speculative log are rolled back. `retainedMill` and `retainedMana`
  identify the exceptions; the original priority holder may act again
  (734.1–2). A missing answer or fuel suspension instead requires replay
  of the command from its checkpoint.

This is not a general undo mechanism for shuffles, reveals, random costs,
dependent mana abilities or replacement draws. An unmodeled reversal
returns `indeterminate`; combining an earlier library change with a mill
cost returns `unsupported`. Repeated descriptors are separate payments,
not a simultaneous sacrifice group. The [checked kernel](../src/judge_cost19.rs)
proves index bounds, uniqueness and the library-last constraint for accepted
orders, plus exact mill affordability. Object eligibility, component
construction, event capture and replay are Rust adapter behavior covered
by [CLI regressions](../tests/judge_cost19.rs).

## Changing targets on the stack

Use a trusted `retarget` effect in `apply` or a resolving program. Supply
the **complete final list** in the original slot order, not successive edits.
For example, swap the two targets of the spell in local target slot 0:

```json
{"type":"retarget","instruction":{"kind":"changeAll",
  "subject":{"spell":{"target":0}},"targets":[{"player":1},{"player":0}]}}
```

`{"spell":{"object":20}}` names an exact stack incarnation instead.
For an ability, use `{"ability":{"index":0,"source":7}}`: zero is the
top **at execution**, after the resolving frame has been removed. The
source is checked but may have left play. The index disambiguates repeated
activations; it is a trusted reference, not a persistent ability ID or a
new target kind. Only a spell subject using a target slot participates in
the resolving effect's ordinary target recheck.

* `changeAll` requires every slot to change (115.7a); `changeOne` requires
  one (115.7b). If no such assignment exists, submit the old list. The
  resolver checks feasibility and keeps the entire original list, even
  for an otherwise legal partial `changeAll`. An incomplete mandatory
  choice when a full choice exists, an illegal replacement, or a duplicate
  in one group rejects the command. Use `optional` for a granted option
  to decline a mandatory change.
* `changeAny` and `chooseNew` allow any subset, including none (115.7c–d).
  Unchanged slots may already be illegal. New targets use the affected
  frame's controller, source and original targeting restrictions. Only the
  final list is checked (115.7e). The bound effects, modes and distribution
  stay in their original positions (115.7f, 700.2f).
* `targetGroupIds` parallels `targetGroups`, numbering nonempty phrases
  from zero without gaps. Within a phrase the kind is uniform and targets
  must be distinct (115.3). With neither vector, all targets form one
  group. Older grouped frames without IDs still resolve, but retargeting
  them is `unsupported`: adjacent identical kinds need not be one phrase.

The instruction supplies the chooser's decision, not authority to make it.
It does not infer card text, implement targeting abilities by ordinary
`Target`, or model cross-phrase restrictions such as “another” beyond
the existing predicates. The [Verus kernel](../src/judge_retarget19.rs)
checks replacement counts and thresholds. Stack lookup, candidate
enumeration, legality and atomic writes are Rust behavior exercised by
the [CLI tests](../tests/judge_retarget19.rs).
