# Combat declarations and damage (v8)

Run `cargo run --locked --offline --bin rust-mtg` and send this JSON on stdin.
The block is legal: one blocker can block two attackers, and the defender
pays one mana, not one per edge. Removing `additionalBlocks` rejects the
declaration; deleting both edges declines the cost and spends nothing.

```json
{"version":8,"operation":"adjudicate","state":{
  "active":0,"priority":0,"turn":1,"nextId":4,"step":"declareBlockers",
  "players":[{"life":20},{"life":20,"mana":[1,0,0,0,0,0]}],
  "objects":[
    {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield","front":{"types":["creature"],"power":2,"toughness":3}},
    {"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield","front":{"types":["creature"],"power":2,"toughness":3}},
    {"id":3,"card":3,"owner":1,"controller":1,"zone":"battlefield","front":{"types":["creature"],"power":3,"toughness":4,"combat24":{"additionalBlocks":1,"blockTax":1}}}
  ],
  "combat":{"attacks":[{"attacker":1,"defender":{"player":1}},{"attacker":2,"defender":{"player":1}}]}
},"actions":[{"actor":1,"action":{"type":"block","blocks":[{"blocker":3,"attacker":1},{"blocker":3,"attacker":2}]}}]}
```

**Declarations (508.1, 509.1).** `front.combat24` describes the evaluated
permanent. `attackTax`, `blockTax` are generic mana per chosen creature;
`attackLife`, `blockLife` are life per creature. `taxAttackingController`
adds generic mana per creature attacking the source's controller directly
(not their planeswalkers or protected battles); distinct sources stack.
`attackRequiresControl` names a permanent type the attacker’s controller
must control. A nonpermanent type is an invalid request, even with no
declared attacks. `maximumBlockers` caps blockers on that attacker; zero
prohibits all blocks. `additionalBlocks` increases a blocker's normal
one-attacker capacity. Duplicate edges are never valid.

Omitting a taxed creature or avoiding a taxed player declines the
corresponding cost. Having mana available does not elect to spend it.
Requirements still consider all free alternatives, including untaxed
companions and defending permanents. The proposed assignment elects its
own costs; it cannot opt out of an otherwise feasible requirement.
Eligibility and requirements come from the original battlefield. To
determine whether payment is optional, the engine projects each candidate's
declaration tap (unless vigilant) without triggering events. It does not
search arbitrary dependencies between different candidates' hypothetical
cost changes. The actual payment uses all declared taps together.
General and pair-specific blocking requirements count separately. The
bounded search compares legal simultaneous sets of edges, respecting menace
and caps; exhausted fuel suspends the transaction.

**Combined profiles.** Encore scores its designated player only when that
attack is available under the elected costs. Crew contributors remain tapped
and cannot attack or enlist while tapped. Provoke adds a requirement for its
specific blocker/attacker pair, subject to evasion and the battle protector.
The declaration checks capacity, costs and requirements before banding
propagates blocks; each resulting pair occurs once. Use `chooser` on damage
packets when banding changes the assigning seat. Declaration payments also
update protected firebending mana. `combat24` follows ability loss and text
replacement. A merged or combined face with two such profiles stops at
`multipleCombatProfiles` rather than silently choosing one. Run
`cargo test --locked --offline --test judge_bridge24` for mixed examples.

Optional `action.combat24.manaSources` lists mana activations in declaration
order. `mana` specifies the exact six-lane debit. Without it, choices select
among available lanes until the rest is forced. Life and mana amounts are
locked; SBAs wait until declaration finishes. Band formation uses the
pre-tap battlefield (508.1e). Optional enlist and exert choices and the
price use the battlefield after attackers tap, before any mana activation
(508.1f–i). A failed or incomplete command
does not commit blocks, taps, or payments. On an illegal payment `keepMana`
can retain independent tap-only mana activations under the shared 734 reversal
contract. Exert remains the existing optional attack cost.

**Damage (506.4, 510.1, 702.19).** The existing `assign.hits` is one joint
announcement supplied by the trusted adjudication caller. A blocker divides
its power among the attackers it still blocks, not its full power per attacker.
Zero shares are omitted. CR 510.1c–d does **not** impose a damage assignment
order. Trample checks lethal assignment using *all* simultaneous packets,
before replacement and prevention. `trampleOverPlaneswalkers` also permits
excess to the planeswalker's controller once total assignment to it reaches
its loyalty. Deathtouch does not lower that threshold. If the planeswalker
leaves combat, including when a departing source removes its planeswalker
type, its former defending seat may receive excess; a former battle
protector is not a substitute recipient. Changing control does not turn an
old attack into an attack on the new controller. A Siege's controller can
attack it; only its protector declares its blocks.

**Proof and limits.** `src/judge_combat24.rs` proves the subset search's
successor pivot (all earlier edges are set, exhaustion iff all are set), a
distinct-edge capacity bound, exact lane settlement with conservation, and saturated addition for
incoming assignments (all representable lethal/loyalty thresholds survive).
The v8 command actually calls these kernels. Serde input, face evaluation,
history extraction, election of costs, search completeness, packet generation
and SBA execution are Rust adapter logic, tested through `judge_combat24`.
Snapshots are trusted, not reconstructed histories. Legacy snapshots missing
a departed target's type may stop at `formerDefenderType`. The descriptors
do not interpret arbitrary card text, nonmana costs other than the stated life
and exert costs, or arbitrary tax modifications. This is not independent
authentication of each controller's damage choices. Removing the last defense
counter from a Siege still stops at `310.12b` without committing any combat
damage: the intrinsic transformed-cast procedure is outside this contract.
