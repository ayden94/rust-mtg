# Combat keyword profiles (v8)

Run `cargo run --locked --offline` with this request on stdin:

```json
{"version":8,"operation":"adjudicate","state":{
  "players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
  "nextId":100,"step":"combatDamage",
  "objects":[{"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
    "front":{"types":["creature"],"power":3,"toughness":3,
      "battle23":[{"toxic":2},{"poisonous":1}]}}],
  "combat":{"hadAttackers":true,"attacks":[{"attacker":1,"defender":{"player":1}}]}},
  "actions":[{"actor":0,"action":{"type":"assign","hits":[
    {"source":1,"victim":{"player":1},"amount":3}]}},
    {"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]}
```

Player 1 ends at 17 life with three poison counters. Remove both passes:
two counters are already present and poisonous is still on the stack.
Full prevention suppresses both. A lethal toxic result is checked before
stack placement. Run `cargo test --locked --offline --test judge_battle23`
for the other examples; [the index](../rules/abilities702.tsv) gives the exact
test and remaining limits for each of the 32 headings.

## Inputs and timing

* `front.battle23` is a list of copiable abilities, e.g. `["shadow",
  "battleCry",{"rampage":2},{"landwalk":{"subtype":"Island"}}]`. Numeric
  keyword parameters are unsigned 16-bit integers. Landwalk can also require
  a card `kind` and a `legendary` boolean. Repeated triggers are separate.
  Full ability loss clears the list. There is no individual layer grant/remove
  vocabulary for this list.
* Supply `battle23:{"band":7,"enlist":[3]}` on an attack record for the
  optional band label and/or recruit IDs. All members share a defender;
  `"banding"` or `{"bandsWithOther":"Warrior"}` supplies eligibility.
  When banding changes who assigns a source's damage, give the corresponding
  seat as `chooser` on each of its hits. `assign.actor` stays the active seat.
  Menace and other restrictions check declared blocks before band propagation.
* `front.abilities` entries with `battle23:"boast"` use the existing program
  and cost. `"ninjutsu"` and `"commanderNinjutsu"` use the same activation
  and cost path without a separate effect program. For these, put the
  unblocked attacker ID in `proposal.battle23`. The same proposal field
  on a cast selects `{"sneak":{"generic":1}}` from `front.battle23`.
  Use normal payment and priority. Returning the attacker is last; arbitrary
  interleavings with other components are not modeled. Ordinary hand reveal
  reversal limits still apply. Entering attacking is not declaring an attack.
* Choices use the standard zero-based command replay. Order simultaneous
  triggers before targeting. Provoke chooses its target when stacked and
  `[false,true]` on resolution. Myriad offers decline then eligible defenders
  per opponent; mobilize chooses each token's defender. Token entry shares
  creation doubling and `batchChoices` replacement handling. Delayed exits
  use the created identities, not later incarnations. Use `mentored`,
  `trained`, `firebent` or `boasted` for ordinary observers.

## Boundary

As elsewhere in v8, checkpoints are trusted, not player reports. Replay
the entire returned state: frame `battle23` stores a pending instruction,
combat `battle23` stores provoke requirements, permanent `status.battle23`
stores turn/renown history, and player `battle23` counts protected red
already included in mana lane 3. The adapter checks identities, seats,
turn bounds and pool limits, not the history that produced a checkpoint.
Boast history tracks declared attackers with a boast ability at declaration.
Myriad uses current copiable values or the declaration snapshot on departure.
Simultaneous token departures with interacting exit observers, mixed-payment
red provenance choices, ad hoc combat effects and shared-team turns are not
modeled. Targeted combat triggers in limited-range games stop explicitly.

`src/judge_battle23.rs` verifies the ordinary band membership inequality,
the exact bounded rampage product, and conservation and retention of
firebending mana. Those functions run in declaration, resolution and step
expiry. Serde, layer projection, event selection, player decisions, costs,
stack ordering, zone transitions and state checks are Rust integration code
tested through the CLI, not covered by those arithmetic proofs.

## Combining battle23 and active23

A face can carry both families of descriptors. Use separate ability indices
for e.g. cycling and ninjutsu; selecting one index never activates the other.
A single activation with both profiles, or a proposal naming the other
family's choice, is illegal. Beam me up and Sneak are alternative costs:
select one, not both. Sneak does not grant access to the graveyard.
Printed keyword zones still apply to Forecast and Exhaust even if a
selection lists additional zones; listing fewer zones restricts them.

Declare the whole attack group in one command. Crew must resolve before a
Vehicle can attack as a creature; Saddle must resolve before a `saddled`
selector applies. Neither overrides sickness, tapping or an attack restriction.
Contributors tapped for either cost cannot also attack or enlist while tapped.
After blockers, an untapped vigilant attacker may crew, or tap for mana and
then pay a return cost. Tapping does not remove it from combat. Ninjutsu and
Sneak return an unblocked attacker last, after ordinary payments. If an
additional discard spends the ninjutsu source itself, the return cost is
still paid; resolution cannot put that old hand identity onto the battlefield.

Copy and text-replacement layers transfer both lists of printed abilities,
including combat traits and Beam text, but not saddle, attack or activation
history. A merged or combined split face can represent only one Beam cost;
two stop as unsupported. An Encore token can inherit Decayed: its end-combat
sacrifice and Encore's next-end-step sacrifice remember the same token ID.
Neither can sacrifice a later incarnation. The existing sequential-exit,
trusted-checkpoint and fixed payment-order limits still apply.

Run `cargo test --locked --offline --test judge_battle_active23` for the
mixed CLI cases. These interactions are Rust integration coverage, not
additional Verus claims.
