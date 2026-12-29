# Effect instructions

Choose the effect's `type` before filling in `instruction`. The examples are
commands for the `actions` array of a trusted [`adjudicate` request](README.md#play-a-land-and-use-it).
They need the matching game state and cannot run on their own.

| Effect type | Use it for |
| --- | --- |
| [`special`](#library-and-token-effects) | Looking, revealing, reordering, shuffling, searching and creating tokens |
| [`perform`](#keyword-actions) | Player and permanent actions such as proliferate, explore and support |
| [`action`](#additional-actions) | Exchanges, clash, fateseal, recruit, learn and heal |
| [`random`](#flips-and-rolls) | Branching on recorded coins or dice |

A subject can be `"controller"`, `"source"`, `"related"`, `{"player":1}`,
`{"object":12}` or `{"target":0}` when the instruction allows that kind of
subject. Only the last form refers to a declared target slot. A forced option
consumes no answer. For `choiceRequired`, [replay the full answer prefix](README.md#replay-a-choice).
Keep the response and private choices on the host.

[Back to v8 operations](README.md#operations)

## Library and token effects

Use a `special` effect wherever an effect program is accepted. For example,
this trusted `apply` command searches the actor's three-card library, selects
the first matching land, reveals it, puts it into hand and shuffles the rest:

```json
{
  "actor": 0,
  "action": {
    "type": "apply",
    "effects": [{
      "type": "special",
      "instruction": {
        "kind": "search",
        "subject": "controller",
        "filter": {"type": "land"},
        "reveal": true,
        "permutation": [2, 1, 0]
      }
    }]
  },
  "choices": [1]
}
```

All instructions take a player `subject`, using the existing effect subject
syntax. The player acts on their own library or creates the token. An absent
or illegal resolving target is skipped.

### Library actions

- `revealTop` and `lookTop` take `count` (u16), limited to the available
  cards. A `reveal` event identifies cards shown to everyone. A `lookTop`
  event identifies only the indicated viewer and the objects they saw.
  Neither moves cards. These are momentary instructions, not continuous
  visibility permissions or tracking of cards still revealed during a
  later shuffle (CR 609.3, 701.20a–e).
- `reorderTop` takes the same `count`. After looking, the owner chooses
  the next top card repeatedly from remaining object IDs in original order.
  The last card needs no answer. Other slots and identities are unchanged
  (400.5, 401.4). This is not a shuffle.
- `shuffle` takes `permutation`, a complete list of zero-based source
  indices in destination order, top first. `[2,0,1]` on `[A,B,C]` gives
  `[C,A,B]`. Empty and singleton libraries require `[]` and `[0]` and
  still generate a shuffle event (701.24a, 701.24e).
- `search` takes `filter`, `permutation` and optional `reveal` (default
  false). Filters are `"any"`, `{"type":"creature"}`, `{"subtype":"Elf"}`
  or `{"manaValueAtMost":2}`. Use a `Kind` for type; subtype matching ignores
  ASCII case. Only the front face counts (712.6a). A quality filter offers
  `null` first for failure to find, then matching IDs top first. `"any"`
  must find one card when possible. A found card moves to hand via ordinary
  zone movement, not draw. The shuffle always happens, even on failure to
  find (701.23a–e). Supply the permutation of the **entire pre-search**
  library. The engine drops the chosen card from that order. To make the
  whole search and shuffle optional, wrap the effect in `optional`.

A shuffle witness is
**not a player decision**. A trusted caller must supply independently
randomized, private permutations. The engine does not sample, measure
randomness or enforce secrecy. `src/judge_keywords.rs` proves the successful
inverse check's length, bounds and round-trip property. The adapter checks
both directions before using a permutation; witness construction, filtering,
object swaps, and the transaction are outside that proof.

### Tokens

`{"kind":"investigate","subject":"controller"}` creates a Clue and records
investigation (701.16a). `{"kind":"create","subject":"controller","token":"food"}`
creates one predefined token. Supported values are `food`, `walker`, `shard`,
`clue` and `mutagen` (111.4, 111.10b/d/e/f/v). These use typed faces and
ordinary activated abilities, with costs, targeting and resolution handled
by the same paths as other permanents. No behavior is inferred from names.
`treasure` returns `unsupported` (111.10a): the fixed-lane tap path cannot
also sacrifice and choose a color, and a stack-based activation would
violate 605.3b.

No search outside the player's own library, multi-card search, library
search replacement, or new reveal/search/shuffle/investigate trigger signal
is modeled. Events do not grant persistent access to hidden zones.

## Keyword actions

Use a `perform` effect in an effect program. For example, if only permanent
12 and player 1 have counters, this command proliferates on 12 but not 1:

```json
{
  "actor": 0,
  "action": {
    "type": "apply",
    "effects": [
      {"type":"perform","instruction":{"kind":"proliferate","subject":"controller"}}
    ]
  },
  "choices": [1, 0]
}
```

### Player subjects

| `kind` | Extra fields | Behavior |
| --- | --- | --- |
| `proliferate` | — | One `[null, recipient]` decision per eligible permanent in battlefield order, then each eligible live player in APNAP order. Index 0 skips, 1 selects. The selected counter kinds are frozen before applying any changes. Includes `plus`, `minus`, `loyalty`, `defense`, and player `poison` only (701.34a). |
| `populate` | — | Choose a controlled creature token by object ID. Eligibility uses current characteristics; the new token uses only copiable values. No candidate means no token. Double-faced originals return `unsupported` (701.36, 707.2, 707.8a). |
| `bolster` | `count` u64 | Choose among controlled creatures tied for lowest evaluated toughness; propose that many +1/+1 counters (701.39a). |
| `blight` | `count` u64 | Mandatory instruction, not an optional payment: choose a controlled creature for −1/−1 counters (701.68a). |
| `amass` | `count` u64, `subtype` `"Zombie"` or `"Orc"` | Create a black 0/0 Army of that subtype if needed, then choose a controlled Army creature. Add counters and, if missing, the subtype as a continuous effect, not a copiable change (701.47). Other subtype parameters return `unsupported`. |
| `investigate` | — | Same Clue with an activated ability as `special` → `investigate` (701.16a). |

### Permanent subjects

- `adapt` with `count` (u64) proposes +1/+1 counters only when the permanent
  has none of that kind (701.46a).
- `explore` reveals the controller's top card. A land moves to hand without
  a draw. Otherwise propose a +1/+1 counter, even on an empty library. For
  a revealed nonland, index 0 keeps it on top and 1 moves it to the graveyard
  (701.44a–c).
- `connive` with `count` (u16; use 1 for ordinary connive) draws through the
  replacement engine. Then the controller chooses up to that many cards,
  stopping only when the hand runs out. Each pick names a current hand ID;
  picks are in final graveyard order, top first. The counter proposal counts
  nonlands actually discarded, not cards drawn. Zero does nothing (701.50).

These are individual actions, not simultaneous multi-permanent explore or
connive. A departed `"source"` can use the ability frame's `lastController`
for those two actions. A missing target is skipped; arbitrary retired object
IDs carry no last-known information. Card checks use front faces (712.6a).

### Support

`{"type":"perform","instruction":{"kind":"support","count":2}}` uses the
frame's entire declared target list, not resolution-time choices. Set the
ability's `targetKind` to `"creature"`, `minTargets` to 0 and `maxTargets`
to `count` (u8). Do not mix distinct target groups. A permanent ability
cannot support its own source. Each still-legal target receives one
+1/+1 counter proposal (701.41a, 608.2b). A trusted direct `apply` has no
targets. Use a stack frame or cast/activate to exercise targeted support.

All counter changes use the existing replacement and post-command
state-based action machinery. Events report actions and proposed amounts;
use `change` events for amounts actually placed. No shared team poison,
additional counter types, keyword-specific trigger signals, or new
cross-instruction references are introduced.

## Additional actions

To exchange life totals with the player in the first target slot, declare
that target normally. Put this effect in the resolving program:

`{"type":"action","instruction":{"kind":"exchangeLife","first":"controller","second":{"target":0}}}`

| `kind` | Fields | Resolution |
| --- | --- | --- |
| `exchangeLife` | `first`, `second` (players) | Freeze both old totals. A lower player's `cantGainLife` prevents both legs. Otherwise propose the difference through the life replacement and trigger engine. Equal totals do not trigger or consume a replacement (701.12a,c). |
| `exchangeControl` | `first`, `second` (permanents) | Use current evaluated controllers. If either permanent is gone, or the controllers match, create no effects. Otherwise create two ongoing layer-2 changes with the same timestamp; neither object changes zones (701.12a,b). |
| `clash` | `subject` (player) | Choose a live opponent, reveal both library tops, then choose top (0) or bottom (1) in APNAP order. The `clash` event reports the winner, or `null` on a tie. A single revealed card beats an empty library even with mana value zero (701.30a–d). |
| `fateseal` | `opponent` (opponent of the frame controller), `count` (u16) | The frame controller inspects up to `count` cards, chooses top/bottom for each, then orders each group top-first. Non-inspected cards retain their order and identities (701.29a). |
| `recruit` | `subject` (player) | Draw through replacements, discard one card if possible, and create a white 1/1 Human Soldier only for a nonland discard. A prohibited draw does not cancel the discard (701.70a). |
| `learn` | `subject` (player) | Choose `decline`, `outsideLesson`, or one of the offered hand IDs to discard and then draw. The outside branch returns `unsupported` without committing the action: snapshots have no outside-game collection (701.48a). |
| `heal` | `subject` (permanent) | Remove all marked damage, not counters or deathtouch history (701.69a). |

**Scope.** This is not a general exchange operator for zones, text boxes, or arbitrary
numbers. The game snapshot does not encode a prohibition on life loss; `cantLose`
means *cannot lose the game*. A life exchange with a redirect or change-of-kind
replacement for life gain/loss returns `unsupported` rather than evaluating a
potentially overlapping pair in sequence. Control exchange does not adjudicate an
attacked permanent changing controllers during combat. Clash compares the front-face
mana values supplied by the snapshot and reports its winner; it does not supply a
new cross-instruction conditional. No goad, suspect, or detain designation is implied.

## Flips and rolls

`random` is an effect, not a source of entropy. A trusted adjudicator supplies
the outcomes, applicable overrides, rerolls and net modifier. The engine checks
the record and selects effects; it cannot verify equal probability, consent to
a substitute, call timing or the authenticity of the record. Keep future
outcomes private. A replay uses the **same** record; repeated execution of the
same program does not draw fresh randomness.

Example `apply` command, with a tied minimum resolved by the second offered
option (original die index 2):

```json
{
  "actor": 0,
  "choices": [1],
  "action": {
    "type": "apply",
    "effects": [{
      "type": "random",
      "instruction": {
        "type": "roll",
        "sides": 6,
        "count": 3,
        "rounds": [{"rolls": [2, 6, 2]}],
        "ignore": "lowest",
        "modifier": -1,
        "table": [{
          "min": 6, "max": 6,
          "effects": [{"type": "change", "subject": "controller", "kind": "gainLife", "amount": 2}]
        }]
      }
    }]
  }
}
```

The retained faces are `[2,6]`, the modified results `[1,5]`, and the total
6. Without `choices`, this command requests a decision and commits no events.

### Instruction forms

The frame controller is the player flipping or rolling. All branch lists use
the normal `Effect` schema. Unknown fields are rejected.

- `{"type":"flip","result":"heads","heads":[],"tails":[]}` selects by side
  without declaring a winner (705.1–2).
- `{"type":"call","call":"tails","result":"heads","win":[],"lose":[]}`
  compares the call with the effective side. Omitting `call` requests the
  controller's choice (`heads`, `tails` in that order). Both forms accept an
  optional `forced` side. Only `call` accepts `forceWin:true` to override the
  comparison for the flipper (705.3). The `coinFlipped` event records the
  effective side; only called flips report `call` and `won`.
- `roll` requires positive `sides` (u32), `count` (u16) and a sequence of
  `rounds`. Each `rolls` array has exactly `count` faces in `1..=sides`.
  An optional `reroll:{"index":0,"result":4}` replaces one zero-based entry
  before applying the uniform, signed i32 `modifier` (default 0) to each
  retained die. Optional `ignore` removes one of at least two dice:
  `lowest` uses all tied minima as options, `choose` offers all indices.
  Options follow original order; a single option requires no answer.
  A uniform modifier preserves the order. `diceRolled` contains only retained
  natural and modified results, their signed total, and whether the two
  retained results match (706.1–2, 706.5–6).
- Optional `table` rows compare the **sum** to inclusive `min` and optional
  `max` (i64); omit `max` for an open upper end. Ranges must be ascending and
  disjoint. A gap runs no row. Optional `doubles` effects require two retained
  dice and run after the row on a match. A row with `again:true` consumes
  another round with the same settings. Missing or unused rounds are illegal
  unless the game already ended (706.3–4).
- `{"type":"planar"}` returns `unsupported` (706.7), not a numeric roll.

### Boundaries

For Planechase, use [`variant`](multiplayer.md#planechase-and-archenemy), not
`random`. The random effect does not implement dedicated roll/flip triggers,
stored results (706.8), paid or competing modifiers, wins assigned to another
player, or fresh draws for reused abilities. Nonempty branches on targeted
frames return `unsupported` rather than rechecking targets mid-resolution
(608.2b). Use untargeted frames for these instructions.

Results mark the staged transaction irreversible for mana-retention handling.
Normal action rollback still applies on errors, missing decisions and
suspension. Repeated rounds consume fuel iteratively. More than eight active
random branch calls suspend at the representation limit, independent of fuel.
`src/judge_random.rs` specifies call matching, bounded face arithmetic and
the attained minimum in Verus; record ingestion, branch dispatch and replay
are Rust adapter behavior covered by `tests/judge_random.rs`, not a proof of
fairness or of the entire adjudication pipeline.
