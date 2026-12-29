# Deck construction, setup and player views

Choose the operation by the data you have. A legal deck list alone cannot
start a game: `setup` also needs the actual order and mulligan decisions.

| Operation | Input | Result |
| --- | --- | --- |
| [`deck`](#deck-construction) | One list grouped by equivalent names and a format policy | A construction verdict, no game state |
| [`setup`](#game-setup) | Physical cards for every seat and a pregame transcript | A private `state` to pass to `adjudicate` |
| [`view`](#player-views) | A private `state` and an authenticated viewer's seat | A filtered snapshot that cannot resume play |

[Back to v8 operations](README.md#operations)

## Deck construction

Send this complete request on stdin. The check covers construction, not
shuffling, draws, ownership, or live game state. It does not fetch Oracle
records, resolve names, or decide which tournament policy applies. The caller
attests those facts (CR 100.6, 108.1). A legal result is conditional on them.

```json
{
  "version": 8,
  "operation": "deck",
  "format": "constructed",
  "policy": "legal",
  "cards": [
    {
      "printings": [{"englishName":"Mountain","main":53,"sideboard":0}],
      "types": ["land"], "basic": true, "traditional": true,
      "copies": "standard", "legality": "legal"
    },
    {
      "printings": [{"englishName":"Seven Dwarves","main":7,"sideboard":0}],
      "types": ["creature"], "traditional": true,
      "copies": {"atMost":7}, "legality": "legal"
    }
  ]
}
```

This returns `status: "applied"`, `verdict: "legal"`, `main: 60`,
`sideboard: 0`. Adding one more Dwarf to the sideboard violates the declared
limit (CR 113.6n). Changing its legality to `restricted` instead imposes a
one-copy cap even with a permission to play more.

### Declarations

- `format` is `constructed`, individual `limited`, or `commander`.
  `policy` covers **all remaining** format requirements including completeness
  of pool and name declarations: `legal` (satisfied), `banned` (prohibited),
  `unknown` (facts missing), or `external` (needs another adjudicator). Use
  `external` for unmodeled restrictions, not `legal`. Each class also needs
  `legality` with those same options or `restricted`. A card's own permission
  never waives a ban or restriction.
- Each `cards` entry is one complete name-equivalence class. In `printings`
  put one or more records with exact `englishName`, optional `printedName`,
  and nonnegative u64 `main` and `sideboard` quantities, not both zero.
  Put translations under the same English name; put interchangeable English
  names in the same class (CR 201.2, 201.3b). English names cannot overlap
  classes. No case folding, translation or text parsing is performed. Use
  external review for overlapping multi-name cards not expressible as classes.
- Declare `traditional` (CR 108.2a), nonempty `types` (native v8 card types),
  `basic` for lands and optionally `snow`. Only the basic land supertype,
  not snow or a land subtype, gives the ordinary copy exemption (CR 205.4).
  `copies` is `standard`, `unlimited`, or `{"atMost":N}` for a positive
  u64. The latter two assert an applicable Oracle construction ability,
  not a format policy. Missing declarations needed for a decision never
  establish legality.
- Constructed: at least 60 main, at most 15 sideboard, normally up to four
  combined per nonbasic name. Limited: at least 40 main; supply `pool` per
  class, the total allocated including any supplied basic lands. Every copy
  must be in main or sideboard; no ordinary four-copy limit. Include all
  sideboard-only classes. No team or supplementary pools (CR 100.2–5).

### Commander

Count the designated cards in `main` (exactly 100); no sideboard. Nonbasic
names normally occur once. On one or two classes designate one main copy
each with a `commander` object, for example:

```json
{"legendary":true,"vehicle":false,"spacecraft":false,
 "canBeCommander":false,"partner":"partner"}
```

The four booleans are required. `canBeCommander` asserts an explicit
permission under CR 903.3a, not an eligibility guess. Otherwise a lone
commander must be legendary and a creature, Vehicle, or Spacecraft with
`hasPtBox: true`. For a pair, both must be legendary and declare the selected
`partner` ability: matching `partner`, `characterSelect`, `fatherAndSon`,
`friendsForever`, `survivors`, or reciprocal `{"with":"Other English Name"}`
using submitted names. `none` denies pairing; `other` requests external
review (including Background and Doctor combinations). See CR 702.124.

Declare `identity` on **every** class, a distinct subset of 0–4 (WUBRG);
`[]` is colorless. Supply the full pregame result including applicable
other faces, alternative characteristics and choices, excluding reminder
text. The checker compares each set against the union of the commanders'
identities, not just printed colors (CR 903.4–5). Supply `basicLandTypes`
for each land, e.g. `[]` or `["Plains","Island"]`. If nonempty, also give
`produces`, all producible colors in the same numeric encoding, including
intrinsic ones (CR 305.6, 903.5d). The `commandZone` event identifies the
designations by zero-based class index (CR 103.2c, 903.6). No `Game` is
created and this does not extend `setup`'s single-commander contract.

### Read the deck verdict

Read `status` first. When several conditions apply, the first matching row wins.

| Condition | `status` | `verdict` |
| --- | --- | --- |
| Known violation | `illegal` | `illegal` |
| Needs external review | `unsupported` | `external` |
| Missing facts | `indeterminate` | `unknown` |
| All declared checks pass | `applied` | `legal` |

`events` explain counts, violations and outstanding facts in input order with
CR references. `copies.details.limit` is the cap before format restrictions;
a null value does not establish permission. An unsupported format or a
missing format or list can stop the check with a rule and reason but no
verdict. Only `illegal`, `invalidRequest` and `invalidState` exit 1. The latter
two indicate malformed fields or contradictory declarations.

The optional `u64` budget (`fuel`, default 65536) charges one unit per class
and printing, plus one per class for Commander identity checks. Exhaustion
or count overflow returns `suspended` without a verdict. Verus checks sums
and optional upper bounds, not declarations or the entire adapter.

## Game setup

`setup` replays a completed pregame transcript. It returns a trusted, **unredacted**
`state` for `adjudicate`, not a player view. It does not authenticate a player,
download card data, generate randomness, or verify that shuffles were fair.

Pipe this Python program's output to the CLI. Seat 1 starts and takes one
mulligan. The fixed permutations make the example reproducible; they do not
randomize the decks.

```python
import json

plains = {"basic": True, "front": {"name": "Plains", "types": ["land"],
          "subtypes": ["Plains"], "manaLane": 0}}
order = list(range(60))
a = {"cards": [plains] * 60, "shuffle": order, "mulligans": []}
b = {"cards": [plains] * 60, "shuffle": order,
     "mulligans": [{"shuffle": order[::-1], "bottom": [59]}]}
print(json.dumps({"version": 8, "operation": "setup", "format": "constructed",
                  "startingPlayer": 1, "players": [a, b]}))
```

Expect `status: "applied"`, `state.active: 1` and `state.step: "upkeep"`.
Count objects in `hand` by owner: seat 0 keeps seven, seat 1 keeps six.

### Deck order and mulligans

- `version: 8`, `operation: "setup"`, `format: "constructed" | "limited" |
  "commander"`. Optional `fuel` is a nonnegative u64 (default 65536).
- `players`: 2–8 decks in clockwise seat order, starting at seat 0.
  `startingPlayer` is the chosen seat, not the chooser. Supply the result of
  the applicable match procedure (CR 103.1, 800.5). No team or shared turns.
- Each deck has `cards`, one entry per physical card, `shuffle`, `mulligans`,
  and, only for Commander, `commander` (one index in `cards`).
  Indices are zero-based and local to that player's **original** `cards`.
- `shuffle` is the complete top-first permutation after all shuffling and
  cuts. Exclude only the commander. Each `mulligans` entry is
  `{"shuffle": [...], "bottom": [...]}`. Each redraw uses a new complete
  permutation of the same set, including the old hand. `bottom` lists distinct
  original indices from the first seven of that permutation, in top-to-bottom
  order at the end of the library. It is required even for intermediate hands.
  The end of the list means keep; `[]` keeps the initial seven.
- Declarations run from the starter clockwise, omitting prior keepers; then
  that round's redraws happen together (CR 101.4e, 103.5). Bottom one on
  the first redraw and one more each time, except in games of 3–8 players,
  where the first redraw bottoms zero (CR 103.5c). A zero-card hand is final.

### Card facts and scope

Each entry has a native `front` Face with nonempty `name` and `types`,
optional `back` Face, and `basic` (default false; the basic land supertype,
not a land subtype). Supply canonical English names, normalizing interchangeable
names to the same key (CR 201.3). Card facts and programs are caller assertions.

- Constructed: at least 60, at most four per nonbasic name (CR 100.2a).
  Limited: at least 40, with the card pool and product eligibility attested
  externally (CR 100.2b). Both use 20 life.
- Commander: exactly 100 including one commander, singleton except basic
  lands, 40 life. The commander must be legendary and a creature, Vehicle,
  or Spacecraft with `hasPtBox: true`. It starts face up in command, outside
  the 99-card shuffle (CR 103.2c, 903.3–7).
- Every Commander card requires `identity`, an array of distinct color
  indices (0–4 = WUBRG; `[]` for colorless). Supply the complete pregame
  identity including applicable symbols, other faces and characteristics,
  not just printed colors. A card with a basic land type also requires
  `produces`, all colors it can produce, in the same encoding. The engine
  checks identity containment and basic-land production against the commander,
  not Oracle text. These construction facts are not added to native `Game`.

Supply only the starting deck. The operation does not model sideboarding,
companions, special commander or copy-limit permissions, starting-player
overrides, opening-hand actions, supplementary decks, tournament legality,
or other variants. Do not use it for games requiring those procedures.

### Resume at the first priority window

`applied` includes `state`, `events`, `remainingFuel`, `version` and `edition`.
Physical card IDs begin at 1 in seat then decklist order. The initial object
IDs match them. Turn 1 starts at the first priority window (upkeep), with
the starter active and holding priority. Opening draws do not increment
turn draws. Pass priority around the table in `adjudicate` to skip the first
draw in a duel or perform it in multiplayer (CR 103.8a,c).

Failure returns no partial state. Missing decisions, missing shuffle or
construction facts, and unsupported formats yield `unsupported`. Inconsistent
facts or illegal plays yield `invalidState` or `illegal`. Malformed JSON
shapes and unknown fields fail decoding. `suspended` indicates fuel or
representation limits (including more than 4096 total cards); retry from
the original transcript.

## Player views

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

### Visible fields and hidden information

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

### When the view is missing

Typed decoding failures return `invalidRequest`; invalid seats and invalid
snapshots return `invalidState` (exit 1). Capacity or evaluation stops
return `suspended`, `indeterminate` or `unsupported` (exit 0). Failures
omit the view, diagnostic strings and input. Malformed JSON is handled by
the CLI before operation dispatch.
