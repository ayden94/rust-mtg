# Version 8 player view

Send one JSON request on stdin. `state` is the same trusted `Game` snapshot
used by `adjudicate`; `viewer` is a zero-based seat in that game.

```json
{"version":8,"operation":"view","viewer":0,"state":{"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":1,"nextId":1,"objects":[]}}
```

The host must authenticate the seat and keep both the request and adjudication
outputs private. This operation neither authenticates a player nor advances
the game. Its response is not a resumable state or a source of action IDs.

Success returns `version: 8`, `edition: "2026-11-06"`, `status: "applied"`
and `view` with `viewer`, `active`, `priority`, `turn`, `step`, `variant`,
`outcome`, `players`, `objects`, and `stack`. A terminal snapshot still
returns `applied`; inspect `outcome` for the result. No events are emitted.

## Disclosure

- `players` is seat ordered. Each entry contains `life`, `mana`, `poison`,
  `lost`, `team`, `handCount`, `libraryCount`, `graveyardCount`, `exileCount`
  and `commandCount`. Counts are per owner and include hidden cards.
- `objects` retains snapshot order after filtering. Libraries and other
  hands contribute counts only, including teammates' hands. The viewer
  can inspect their hand. Face-up battlefield, stack, command, graveyard
  and exile objects are inspectable (CR 400.2, 401.2–3, 402.3, 404.2, 406.3).
  Face-down cards outside the battlefield and stack contribute counts only.
  There are no inferred inspection grants, remembered reveals, shared
  hands, library peeks or exile pile permissions.
- Each listed object has `zone`, `owner`, `controller`, `faceDown` and
  `characteristics`. Battlefield `permanent` adds `tapped`, `damage`, `plus`,
  `minus`, `loyalty` and `defense`. The battlefield uses evaluated control
  and characteristics. The modeled face-down profile is an unnamed 2/2
  creature before modifiers; other face-down profiles are not represented.
  Face-up stack characteristics use the copy or selected printed side;
  elsewhere outside the battlefield and stack they use the front.
- Inspectable objects additionally include printed `front` and nullable
  `back` (CR 712.4). For face-down spells and permanents these are for the
  current controller only, or everyone when `outcome` is present (CR 708.5,
  708.9). This snapshot does not reconstruct reveals on previous departures
  or zone transitions. Every face summary contains only `name`, `types`,
  `subtypes`, `colors`, `legendary`, `world`, `keywords`, `power`, `toughness`,
  `loyalty`, `defense`, `manaValue` and `manaLane`.
- `stack` is top first. Each frame gives `spell`, `controller`, `sourceIndex`
  and ordered `targets`. A target is `{"player":seat}`, `{"index":position}`
  or `null`. Positions and source indices refer only to public objects by
  zero-based position in this response's `objects`; unknown and private
  references become `null`. Positions distinguish masked objects within
  one view, not across snapshots (CR 405.2, 708.6).

No engine IDs, physical card numbers, timestamps, commander maps, raw
objects, status copies, ability programs, last-known faces, waiting frames,
combat records, layers, replacements or unfiltered evaluation are returned.
The host must supply truthful public fields, including names and subtypes.
The Verus contract in `src/judge_view.rs` covers the three-way decision
per object, not JSON projection, layer computation or host authorization.

Typed decoding failures return `invalidRequest`; invalid seats and invalid
snapshots return `invalidState` (exit 1). Capacity or evaluation stops
return `suspended`, `indeterminate` or `unsupported` (exit 0). Failures
omit the view, diagnostic strings and input. Malformed JSON is handled by
the CLI before operation dispatch.
