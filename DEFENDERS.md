# Combat declarations (v8)

`attack`, `block`, and `assign` retain their existing wire formats. An
optional `state.combatRules` array supplies battlefield-independent facts
about the current game. IDs denote **object incarnations**, not physical
cards. A restriction does not follow a creature across a zone change.

| Example | Declaration check |
| --- | --- |
| `{"kind":"attackerLimit","player":0,"maximum":1}` | At most one of that player's creatures can attack. Multiple limits use the smallest. |
| `{"kind":"cantAttackAlone","attacker":12}` | Object 12 cannot be the sole declared attacker. |
| `{"kind":"cantBlockAttacker","blocker":21,"attacker":12}` | Object 21 cannot block object 12. |
| `{"kind":"mustBlockAttacker","blocker":21,"attacker":12}` | One requirement to pair 21 with 12, if feasible. Repeated requirements count separately. |

Restrictions are absolute. The declaration must satisfy the largest
feasible **number** of requirements, not a particular preferred set
(508.1c–d, 509.1b–c). Attack capacity, companions and reachable opponents
matter. Each defender's blocks are checked separately. Menace, evasion,
protection, generic `mustBlock`, and specific requirements interact. A
fuel-bounded search checks competing menace assignments when simpler
bounds do not decide legality. Exhaustion suspends the command and
preserves its checkpoint; it does not make the proposed blocks illegal.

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
