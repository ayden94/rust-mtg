# CR 702 casting profiles (v8)

Pipe this request into `rust-mtg`. The artifact reduces the generic price
before it taps for the blue symbol. Buyback costs two life. After both
passes, player 0 has 18 life, card 1 is back in hand with a new identity,
and creature 2 is tapped.

```json
{"version":8,"operation":"adjudicate",
 "state":{"players":[{"life":20},{"life":20}],"active":0,"priority":0,
 "turn":1,"nextId":10,"objects":[
 {"id":1,"card":1,"owner":0,"zone":"hand","front":{"types":["instant"],
 "spell":{"cost":{"generic":1,"required":[0,1,0,0,0,0]},"price23":[
 {"kind":"affinity","quality":{"type":"artifact"}},{"kind":"convoke"},
 {"kind":"buyback","cost":{"life":2}}]}}},
 {"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield",
 "front":{"types":["artifact","creature"],"colors":[1],"toughness":1}}]},
 "actions":[{"actor":0,"action":{"type":"cast","card":1,"proposal":{
 "price23":{"take":[{"index":2}],"substitute":[{"kind":"convoke","object":2,"color":1}]}}}},
 {"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]}
```

## Printed text and decisions

Use `front.spell.price23` for printed abilities and `proposal.price23` for
choices. `take` lists optional abilities by zero-based `index`, once each.
Only one alternative can be selected, including free casts and existing
alternatives. `cost` uses the ordinary v8 cost schema. Absent choices mean
no optional payment. See [the executable cases](../tests/judge_price23.rs)
and [scope by heading](../rules/abilities702.tsv).

* `buyback`, `kicker`, `entwine`, `squad` add `cost`. For `squad` and
  `kicker` with `multi:true`, set positive `times` on the pick (default 1).
  `bargain`, `offering`, `emerge`, `webSlinging` take a permanent `object`.
  Offering uses `quality` (Selector) and the permanent's `manaCost`;
  emerge optionally replaces its creature requirement with `quality`.
* `gift` takes a `player` on the pick; the printed `gift` is `card`,
  `extraTurn`, `food`, `treasure`, `tappedFish` or `octopus`. Gift, kicker
  and bargain support a `linked` clause: `targets` is a list of fixed
  TargetKinds, `effects` uses local slots. Instant/sorcery clauses append
  after base targets in printed order. Permanent clauses use entry triggers
  with at most one target. Gift delivery precedes the spell's other effects.
* `surge`, `spectacle`, `prowl`, `freerunning`, `webSlinging`, `emerge`,
  `overload`, `awaken`, `cleave` supply an alternative `cost`. Awaken's
  `count` applies to an appended controlled land target. Cleave removes
  the `bracketed` clause. Overload expands one legacy target (creature,
  power-limited creature, permanent, controlled land, player or opponent)
  for direct change/tap/untap/destroy/move effects, without target checks.
* `splice` on a hand card specifies `quality` and `cost`. Supply the ordered
  IDs as `proposal.price23.splice`. A single batch reveal adds the cards'
  spell effects after the main text; use the modal binder's direct effects.
* `escalate` adds `cost` per extra mode. `spree` and `tiered` require
  individual mode costs. All modal profiles use `selection` and resolve in
  printed order. `affinity` uses `quality`; `undaunted` counts opponents.
* `compleated.symbols` lists Phyrexian colors **excluded** from `cost`;
  `lifeSymbols` lists indices paid with two life rather than colored mana.
  `assist` accepts `proposal.price23.assist` with `player`, optional
  `manaSources`, and six-lane `payment`. Replay command `choices` index
  0 to decline or 1 to accept. The helper activates before the caster and
  contributes before other payments. Sunburst counts distinct colors from
  both players' debits; Increment counts their total, including colorless.
  Declined offers, cost reductions and nonmana substitutions count toward
  neither. Spending the helper's Firebending red updates their protected
  balance just as an ordinary payment does. `substitute` lists `convoke`,
  `improvise` or `delve` by `kind` and `object`; only convoke takes optional
  `color` (0–4), otherwise each pays one generic. Substitutions precede
  selected permanent costs, then the ordinary `paymentOrder`.

## Evidence and trust

`cargo test --locked --offline --test judge_price23` checks real CLI
transitions, including failed payments, helper replay, illegal targets and
generated cost/SBA interactions. `src/judge_price23.rs` proves exclusivity
for accepted alternative lists, exact mana-lane subtraction and excess,
bounded substitution, and floored loyalty arithmetic. It does not prove
the Rust adapter, card text, event dispatch, cost scheduling or serialization.
The v8 judge trusts the initial snapshot, including prior-turn-boundary
history in `players[].price23` (cast, lostLife, types, commanderHit),
paid picks in `status.price23` and already-bound stack effects. Normal play
derives those records; new turns clear player history. Replay indices are
not authentication. No arbitrary Oracle parsing, mutation combinations,
unbounded mode search or general interleaving of payment components.
Irreversible reveals use the existing 734 reversal contract.

Spectacle records a player's life loss even when the player regains that
life before a spell is drawn. The tracker looks for the printed cost on
the supplied faces, including cards in hidden zones and the outside pool.
With no such cost, a temporary loss adds no player history that could break
an otherwise exact loop. For games imported mid-turn, supply earlier losses
explicitly via `players[p].price23.lostLife`.
