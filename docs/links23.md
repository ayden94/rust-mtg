# Linked keyword abilities in v8

`front.links23` contains an array of printed profiles; it is not an action
list. A death or entry that matches two instances creates two waiting
abilities. The normal APNAP, target selection, priority, resolution and
state-based action paths are used. A stopped command does not commit its
choices or speculative changes.

Pipe this request to `rust-mtg`. Moving the Equipment from hand triggers
Job Select. The second pass resolves it; the resulting Equipment (10)
is attached to the new Hero (11).

```json
{"version":8,"operation":"adjudicate","state":{
  "players":[{"life":20},{"life":20}],"turn":1,"active":0,"priority":0,
  "nextId":10,"objects":[{"id":1,"card":1,"owner":0,"zone":"hand",
    "front":{"types":["artifact"],"subtypes":["Equipment"],
      "links23":[{"kind":"jobSelect"}]}}]},
 "actions":[{"actor":0,"action":{"type":"move","object":1,"player":0,"zone":"battlefield"}},
            {"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]}
```

| Profile (`kind`, additional fields) | Contract and limits |
|---|---|
| `soulshift`, `limit` | When the permanent goes from battlefield to graveyard, target a Spirit card in the controller's graveyard of mana value at most `limit`. A legal target is mandatory; returning it is optional. Identity and legality are checked again on resolution. No limited-range trigger targeting. |
| `dredge`, `count` | For each permitted draw choose normal processing or one eligible graveyard card/instance. Mill the full requested number through the shared mill path, then return the dredger. An undersized library offers no choice. Mill-to-draw rewrite recursion stops; not a general replacement dependency solver. |
| `haunt`, optional `effects` | A permanent's death or an instant/sorcery finishing resolution in the graveyard creates a targeted trigger. It uses the successor ID, not a later incarnation of the card. A face-up card haunting the dying object can trigger the supplied effect program in exile. No arbitrary conditions on haunted objects, or spell that moves itself *during* its effect program. |
| `recover`, `required`, `generic`, `life` | When a creature goes from the battlefield to the recover card owner's graveyard, choose payment or exile. The shared payer debits colored/colorless requirements, chosen lanes for generic mana and fixed life. A departed card cannot return. No variable life, selected-object costs or in-resolution mana activations. |
| `champion`, `selector` | Entry offers another controlled permanent accepted by the layer selector. Decline sacrifices the source if still controlled. Leave returns the linked exile incarnation under its owner's control; leaving before the entry ability resolves does not retroactively return a later exile. Slots are profile positions, not dynamic gained-ability IDs. |
| `hideaway`, `count` | Look at up to N, select one, exile it face down and bottom the rest. If more than one remains, supply `links23Random:[[...]]` on the resolving **command**, a zero-based permutation of the unchosen cards in library order. Missing, duplicate, or unused permutation data is rejected. The chooser and controllers allowed to inspect it retain access for that exile incarnation (406.3). Use `view`; adjudication state is trusted, not a player view. No shuffled exile piles, legacy enter-tapped inference or Oracle lookup. |
| `livingWeapon` | Create a 0/0 black Phyrexian Germ and attach; a Germ still at zero toughness dies before priority. No implicit stat bonus. |
| `soulbond` | Entry of the source or another creature it controls produces a trigger only if an eligible pair exists. On resolution both identities must still be unpaired creatures under the trigger controller. Select a partner or decline. Control, type and zone changes break a pair; `soulbondPartner` and `{"paired":true}` reference it. No free-form paired ability programs are inferred. |
| `bestow`, `cost` | Set `proposal.bestow:true` and propose one creature target and ordinary payment. A bestowed spell and permanent are Aura enchantments with enchant creature. If the target disappears the spell resolves normally as its printed creature; detachment ends bestow without a zone change. Only one bestow cost, no compound target/mode program. If the host leaves while this Aura is phased out, it phases in as a creature without a detachment trigger (702.26i–j, 702.103g). No general bestowed-spell copy procedure. |
| `exploit`, optional `effects` | On entry, optionally sacrifice a controlled creature, including the source. An actual sacrifice produces an exploit event. If present, the printed rider is a separate untargeted trigger (self-sacrifice supported). Other printed targeting/mode text is not inferred. |
| `afterlife`, `count` | Death makes N white and black 1/1 Spirit creature tokens with flying. Multiple instances trigger separately. Uses ordinary token replacements and batch-entry limits. |
| `forMirrodin` | Create a red 2/2 Rebel and attach; doubled creation allows choice of one token. |
| `jobSelect` | Create a colorless 1/1 Hero and attach. Printed equip costs, continuous bonuses, and other Equipment text remain separate. |

Equipment entry abilities resolve even after the source leaves. They do not
target. Attachment legality is checked against evaluated objects, so an
illegal attachment does not undo a token's creation. The shared engine's
fuel, object and simultaneous-entry limits apply. Limited-range games do
not implement the full participant model for these triggers.
Champion stops before exiling a merged or melded permanent; Haunt stops
when a departing permanent has multiple tracked successor cards.

**Verification boundary.** `src/judge_links23.rs` proves the arithmetic
condition and exact remainder for a Dredge library payment, that a Recover
pool covers all six specific mana requirements and the generic remainder, and the identity,
controller, creature and availability conditions for a pair. The Rust
adapter supplies those facts from game state. The proof does not verify the
interpreter, replacement ordering, the random source, the correctness of
printed descriptors, checkpoint history, serialization or the actions supplied
by players. `cargo test --locked --offline --test judge_links23` drives the
real v8 CLI. [The ability ledger](../rules/abilities702.tsv) names the per-heading witnesses.
