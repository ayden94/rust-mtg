# v8 · Modes, target groups and permissions

Use `selection` on `front.spell` or a member of `front.abilities`. Example
spell for [adjudicate](ADJUDICATION.md):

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

For actor 0, `proposal: {"selection":{"modes":[0,1]},"targets":[{"player":1},{"player":1}]}`
pays one life, then on resolution player 1 gains two and loses three.
Submit zero-based modes in the proposal, **not** command replay `choices`.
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
  602.2a). No library activation or face-down permission procedure.

Do not mix `selection` with legacy mode, target or division declarations.
Direct subject effects, fight, copy, attach/detach, skip and nested optional
effects bind locally; other instruction families return `unsupported` when
selected. No triggered modes, external mode chooser, retargeting, copying
stack frames, or derived permission sources. Permissions are trusted facts.
The [Verus kernels](src/judge_modes.rs) cover bounds, eligibility predicates,
ordered occurrence and weight checks, disjoint target keys and group
membership. Sorting, binding and dispatch are Rust adapter behavior covered
by the [CLI regressions](tests/judge_modes.rs).
