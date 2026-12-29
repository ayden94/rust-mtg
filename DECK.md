# v8 `deck`

Submit one player's list on stdin. This operation checks construction, not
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

## Declarations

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

## Commander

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

## Results

`events` explain counts, violations and outstanding facts in input order
with CR references. `copies.details.limit` is the construction cap before
format restrictions; null is not evidence of permission if facts are missing.
On completed checks, a known violation (`illegal`/`illegal`) takes priority
over outside review (`unsupported`/`external`), then missing facts
(`indeterminate`/`unknown`), then `applied`/`legal`. Unsupported formats or
missing format/list can stop early with a rule and reason instead of a verdict.
Malformed fields or contradictory declarations produce `invalidRequest` or
`invalidState`. Those and `illegal` exit 1; other statuses exit 0. Optional
u64 `fuel` defaults to 65536, one unit per class and printing plus one per
class for Commander identity checks. Exhaustion or count overflow returns
`suspended` without a verdict. The Verus kernel covers exact checked sums and
optional upper bounds, not declaration accuracy or the entire adapter.
