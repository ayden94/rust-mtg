# CR 702: where a card can be played

Run `cargo run --locked --offline` with this stdin. The instant costs one
instead of four, gains two life, then goes to exile (new object 11).

```json
{"version":8,"operation":"adjudicate",
 "state":{"players":[{"life":20,"mana":[1,0,0,0,0,0]},{"life":20}],
 "active":0,"priority":0,"turn":1,"nextId":10,
 "objects":[{"id":1,"card":1,"owner":0,"zone":"graveyard",
 "front":{"types":["instant"],"origin23":{"kind":"flashback","cost":{"generic":1}},
 "spell":{"cost":{"generic":4},"effects":[
 {"type":"change","subject":"controller","kind":"gainLife","amount":2}]}}}]},
 "actions":[{"actor":0,"action":{"type":"cast","card":1,
 "proposal":{"origin23":"cast","payment":[1,0,0,0,0,0]}}},
 {"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]}
```

## Descriptor and decisions

Each `Face` can supply one `origin23` profile. Use normal `cast` or `play`
with `proposal.origin23:"cast"` to choose its procedure. Omit the field
for ordinary casting. The shared `Cost` accepts generic, required WUBRGC,
life and additional payments; `{}` costs zero. Normal permissions, timing,
targets, costs, triggered abilities, counters and SBA checks still apply.

* `flashback`, `evoke`, `dash`, `blitz`, `disturb`, `moreThanMeetsTheEye`,
  `warp`, `escape`, `harmonize` and `mayhem` take `cost`. Disturb and
  conversion require a nonmodal `back`. Escape may add `plus` and `grant`
  (one keyword); use `cost.special:[{"type":"exileGraveyard"}]` and
  `proposal.specialObjects` for other cards. For Harmonize choose `"tap"`
  instead of `"cast"` and list the creature first in `specialObjects`.
  Mayhem with omitted cost instead uses normal `play` after discard.
* `retrace`, `jumpStart` use printed cost plus `specialObjects:[landId]`
  or `discard:[cardId]`, respectively. Put `aftermath` on its own split
  half and choose that `half` normally. Put `fuse` on the left, omit
  `half` when fusing. `prototype` takes `power`, `toughness` and a mana-only
  `cost`. Disguise uses existing `front.disguise` with the turn-up cost;
  use `proposal.origin23:"disguise"` to cast, then `face` / `turnUp` or
  `turnUpPaid` with `route:"disguise"`.
* `{"type":"origin23","card":1,"proposal":{"payment":[2,0,0,0,0,0]}}`
  as an action prepares `foretell` for two generic, or uses the supplied
  `cost` of `plot`, `suspend` (also needs positive `counters`), or `unearth`.
  Only Unearth puts an activation on the stack. Foretell's profile cost is
  for the later spell. For Warp's later normal cast omit `origin23`.
* `madness` and `miracle` take `cost`; `rebound` has none. The first draw
  can offer reveal. On resolution of the linked trigger (also Rebound
  and the last Suspend counter), `choices:[0]` declines, `[1]` accepts.
  With a nondefault cast proposal supply it on the resolving pass, e.g.
  `{"actor":1,"choices":[1],"action":{"type":"passWithCast","proposal":{"payment":[1,0,0,0,0,0]}}}`.
  The trigger controller makes the choice and pays, not necessarily the
  passing seat. Missing choices request replay from the command checkpoint.
  An illegal proposed payment rejects that command; retry with a legal
  proposal or decline. No automatic search for affordable plays.

## Scope and evidence

See [the 23 rows](../rules/abilities702.tsv) for per-heading limits and exact
CLI tests. Run `cargo test --locked --offline --test judge_origin23`.
Test inputs and trusted snapshots include private information; share only
`view`. Preserve `status.origin23`, counters, frames and delayed references
across requests. These are derived history, not cast options. The adjudicator
trusts the host's printed profiles, legal layouts, existing history and
frame programs. It neither parses Oracle text nor infers separate abilities.
Use fixed costs, a single profile per face and ordinary single-card moves;
alternate X, multi-component departures, general competing zone replacements
and arbitrary grant or copy histories are
outside this contract. Layer grants are evaluated before registered layer-6
modifications; dependency ordering with other conditional grants is not proved.

### Combining origin and price profiles

`proposal.origin23` chooses the casting procedure; it does not waive
`proposal.price23` costs. Flashback and triggered Madness, for example,
use the one alternative-cost slot. Kicker, Buyback, reductions and mana
substitutions can still apply. Jump-start adds a discard instead of
occupying that slot, so it can accompany a price alternative. Offering
can change timing but cannot grant zone access or override a prohibition.
Preparation and Unearth activation do not accept spell-price choices.
For supported fixed fused halves, price indices run left half first,
then right. The ordinary payment-order and reversal limits in
[price23.md](price23.md) still apply.

Paid Buyback does not defeat Flashback's exile on **any** stack exit.
If a resolving hand-cast Rebound spell also has paid Buyback, the
controller chooses on the resolving command: `choices:[0]` for hand,
`[1]` for exile and a delayed Rebound trigger. Neither applies on a
countered spell. See `tests/judge_price_origin23.rs` for real CLI cases;
these shared hooks are tested adapters, not a general CR 616 solver.

`src/judge_origin23.rs` proves same-turn versus strictly-later permission,
checked accumulation of nonnegative power reduction and exact time-counter
decrement/last-counter detection. Rust selects inputs and connects those
results to the existing cost, identity, event, trigger and state-check paths.
Those adapters, JSON, choices, card data and replay are tested, not proved.
