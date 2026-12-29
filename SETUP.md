# v8 `setup`

`setup` replays a completed pregame transcript. It returns a trusted, **unredacted**
`state` for `adjudicate`, not a player view. It does not authenticate a player,
download card data, generate randomness, or verify that shuffles were fair.

This Python example generates a complete request. The fixed permutations are
test fixtures, not a way to randomize a deck.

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

## Input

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

## Card facts and scope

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

## Output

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
