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
  602.2a). No library activation or face-down permission procedure.

### Unsupported combinations

Do not mix `selection` with legacy mode, target or division declarations.
Direct subject effects, fight, copy, attach/detach, skip and nested optional
effects bind locally; other instruction families return `unsupported` when
selected. No triggered modes, external mode chooser, retargeting, copying
stack frames, or derived permission sources. Permissions are trusted facts.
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
history, not an alternate damage target. Direct player attacks need no
history entry.

`judge_defenders.rs` specifies the generic required-attack count from
supplied capacities and the group-size predicate used for attack groups
and menace. The Rust scheduler, extraction of those inputs and search of
block assignments are outside that proof. This model does not implement
optional declaration costs, multi-block permissions, battle protectors,
trample over planeswalkers, or arbitrary card-text restrictions.
