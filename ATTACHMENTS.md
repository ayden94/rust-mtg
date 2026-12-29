# Attachment, protection and transformation

All examples here are data fragments for [v8](ADJUDICATION.md).
An attachment stores its host's **current object ID** in `status.attachedTo`.
It is not a physical card reference. The host and item must still be on
the battlefield. An attempt to attach to an illegal permanent leaves any
existing legal link intact; moving to another host assigns a fresh timestamp.

An Equipment face with a restricted equip ability:

```json
{
  "types":["artifact"], "subtypes":["Equipment"],
  "abilities":[{
    "cost":{"generic":1}, "minTargets":1, "maxTargets":1,
    "targetKind":"creature",
    "effects":[{"type":"equip","quality":{"subtype":"Knight"}}]
  }]
}
```

Activate using `activate` with one creature target and the exact payment.
The optional quality and control are checked on activation and resolution.
Losing that quality or changing controller *after* attachment does not
make an otherwise legal Equipment link fall off. `attach` instead takes
`item` and `host` subjects for a direct instruction; `detach` takes `item`.

An Aura face:

```json
{
  "types":["enchantment"], "subtypes":["Aura"], "enchant":"creature",
  "spell":{"cost":{},"minTargets":1,"maxTargets":1,"targetKind":"creature"}
}
```

The supported restrictions are `permanent`, `creature`, `ownCreature`,
`opposingCreature`, `artifact` and `land`. A spell targets its host;
non-spell entry offers an explicit choice among modeled legal hosts.
State checks move an illegal Aura to the graveyard and detach illegal
equipment or fortifications. The model has no player, card-in-graveyard
or spell hosts. Unsupported entry cases return a stop, not a fabricated
host. `opposingCreature` means another controller in this subset.

Set `protection` on a face to a list of source qualities, for example
`[{"color":3},{"type":"artifact"}]`. `subtype`, `colorless` and `everything`
are also available. Represented protection is consulted for targets,
blocking, prevention and attachments. No arbitrary protection clauses,
player protection or unpreventable-damage policy are inferred.

The transform count belongs to the permanent, not the physical card.
An activated or triggered ability referring to its own source compares
that count to the count at stack placement. A delayed trigger captures
it when created. An intervening pair of transformations still invalidates
a stale self-transform. This is not a general implementation of conversion.

See `tests/judge_attachments.rs`. `judge_attachments` proves the typed link
predicate and timestamp transition. `judge_faces::next_transform` proves
checked epoch advancement with the history guard; registering the right
epoch and evaluating the source's characteristics remain Rust obligations.
