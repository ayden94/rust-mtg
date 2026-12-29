# v8 · Damage prevention

Use a `shield` effect in a resolving spell or ability, or in a trusted
`apply` program. These are alternatives, not three mandatory instructions:

```json
[
  {"type":"shield","instruction":{"kind":"next","subject":{"target":0},"amount":3}},
  {"type":"shield","instruction":{"kind":"eachCreature","amount":1}},
  {"type":"shield","instruction":{"kind":"nextFrom","subject":"controller","source":{"object":7}}}
]
```

`next` protects a player or permanent across hits. `eachCreature` gives
independent balances to the creatures on the evaluated battlefield at
resolution. `nextFrom` prevents one entire hit from a specified permanent,
including damage from its independent ability after it leaves. A new object
representing the same card does not inherit either identity. All three
expire at cleanup (CR 615.3–4, 615.6–8, 615.11, 514.2).

Pass the returned state back unchanged. `shields`, omitted when empty, holds
up to 128 records like `{"id":10,"controller":0,"target":{"player":1},"remaining":2}`.
For `nextFrom`, `source` replaces `remaining`. IDs are nonzero, below
`nextId`, and distinct from other shields and replacement IDs. Retired
recipients are inert. In range games the creator must reach the recipient;
`nextFrom` also requires the specified source in range (CR 801.13b).
Legacy damage `prevent`/`reduce` replacements in range games need a source
permanent to establish the prevention controller. With no specified recipient,
both ends of the damage must be in range.

For overlapping effects the affected player or permanent's current controller
chooses among replacement IDs, shield IDs and applicable protection
(`"protection"` or a source-labelled option for a batch). Choices are
rechecked after changes, including redirects. For simultaneous hits on one
recipient, `615.7` options give the number of points to prevent from the
indicated source, leaving a feasible allocation to the other sources. Wide
choices first narrow an inclusive `range`. Replay the whole command with
zero-based choice indices as in [adjudication](ADJUDICATION.md). Only damage
left after prevention contributes to damage triggers, poison or lifelink.

The Verus [kernel](src/judge_shields.rs) bounds the allocation and proves
each successful debit reduces damage and balance by the same amount. Source
matching, timing, batching and choices are Rust logic. Multi-packet redirects,
rewrites into damage, and combinations of competing packets with
damage replacements or one-shots may return `unsupported`. The vocabulary
does not model unpreventable damage, prevention riders, prevention triggers,
property-qualified sources or arbitrary source selection. `nextFrom` takes
an explicit permanent subject, not a general CR 609.7a choice.
