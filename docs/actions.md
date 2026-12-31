# Effect instructions

[CR 701 action witnesses](../rules/actions701.tsv) lists each heading, its
lettered clauses, a shared engine function, a positive CLI test and remaining
limits. This is **not** a full-coverage grade or a change to M18. Run
`cargo test --offline --locked --test actions701` to cross-check the pinned
index and rerun the named suites. A heading requires an applied ruling with
the corresponding operation, not just a citation. CR 701.1 is introductory.

`{"actor":0,"action":{"type":"play","card":1}}` uses the priority window.
A hand land uses the special land action without `proposal`; other cards use
normal casting, with an optional `proposal` (default `{}`). For explicit land permissions and a modal back face, see
[exchange and play exceptions](#m22-exchange-and-play-exceptions).

Choose the effect's `type` before filling in `instruction`. The examples are
commands for the `actions` array of a trusted [`adjudicate` request](README.md#play-a-land-and-use-it).
They need the matching game state and cannot run on their own.

| Effect type | Use it for |
| --- | --- |
| [`special`](#library-and-token-effects) | Looking, revealing, reordering, shuffling, searching and creating tokens |
| [`perform`](#keyword-actions) | Player and permanent actions such as proliferate, explore and support |
| [`action`](#additional-actions) | Exchanges, clash, fateseal, recruit, learn and heal |
| [`random`](#flips-and-rolls) | Branching on recorded coins or dice |
| [`resource22`](#resource-actions-and-payments) | Behold, collect evidence, forage, exert, harness and waterbend |
| [`status22`](#status-and-scaling-actions) | Modify status, double or triple quantities |
| [`variant22`](#dungeons-attractions-contraptions-and-the-ring) | Venture, open, visit, assemble and tempt the frame controller |
| [`identity22`](#face-physical-card-and-zone-identity-identity22) | Convert, meld, incubate, airbend, earthbend and assimilate |
| [`hidden22`](#manifest-cloak-manifest-dread-and-discover) | Conceal cards, manifest dread and discover |
| [`choices22`](#multiplayer-choices-and-disclosures) | Vote, face a villainous choice, time travel, empower Jace, reveal or look |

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
  Neither moves cards. `revealTop` raises `revealed` for each card.
  These instructions are momentary; a pending reveal trigger can extend
  visibility as described under [Showing a card](#showing-a-card)
  (CR 609.3, 701.20a–e).
- `reorderTop` takes the same `count`. After looking, the owner chooses
  the next top card repeatedly from remaining object IDs in original order.
  The last card needs no answer. Reordered cards keep their identities
  unless under active disclosure (400.5, 401.4, 701.20d). This is not a shuffle.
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
- `searchMany` uses the same `filter` and `reveal`, a required `count`,
  optional `portion` (net top-card search restriction) and optional
  `permutation` (omit for no shuffle). `"undefined"` finds nothing.
  Select distinct cards in sequence, with `null` to stop only for a
  quality search. `destination` defaults to `"hand"`; `"top"` reserves
  the picks from the shuffle and puts them on top in selection order.
  Use one count for repeated identical searches before one shuffle.
  `shown` on a pending decision includes the searchable portion for the chooser.
- `shuffleInto` takes `cards` (subjects) and `permutation`. Present owned
  cards in hand, graveyard, exile or command move to the bottom in supplied
  order before permutation validation. Missing identities are skipped; even
  an empty set still shuffles. Use the full resulting library length.
- `searched` and `shuffled` are separate ordinary player signals, including
  failures to find and empty shuffles. `scried` and `surveilled` signal
  completion for positive counts, even on an empty library.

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
`investigated` observes only investigation, not plain Clue creation.
`sacrificedClue` uses the evaluated pre-move subtype and controller on
costs and effects. Destruction does not raise that signal.

For Treasure use `{"kind":"createTreasure","subject":"controller"}`.
The older `create` with `token:"treasure"` still returns `unsupported`.
The new token has `sacrificeForColor`: activate via `mana` or `manaSources`,
not a stack activation. Choose lane 0–4 (WUBRG) in command `choices`.
Tap and sacrifice are both required. `keepMana` cannot replay this ability
by ID; missing answers and invalid payments roll back the speculative move.
Multiple mana abilities on one source and external mode feasibility using
Treasure are outside this profile.

The single-library instruction does not inspect another player's library
or discover replacement effects. For simultaneous or outside searches use
[the batch instructions](#mill-references-and-simultaneous-library-actions). The new executed
Verus contracts in `src/judge_keywords.rs` prove only the minimum of
requested and available counts, and the checked increment for a colored
lane. They do not prove card selection, secrecy, token costs or ordering.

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
| `proliferate` | — | One `[null, recipient]` decision per eligible permanent in battlefield order, then each eligible live player in APNAP order. Index 0 skips, 1 selects. Freeze the selected kinds (`plus`, `minus`, `loyalty`, `defense`, `time`, player `poison`) before any replacement (701.34a). |
| `populate` | — | Choose a controlled creature token by object ID using evaluated characteristics. No candidate means no token. Copy layer-one values, both faces and the current orientation of a double-faced token, not counters or tapped status (701.36, 707.2, 707.8a). |
| `bolster` | `count` u64 | Choose among controlled creatures tied for lowest evaluated toughness; propose that many +1/+1 counters (701.39a). |
| `blight` | `count` u64 | Mandatory: choose a controlled creature for −1/−1 counters. Complete even if none exists (701.68a,d). |
| `payBlight` | `count` u64, optional `effects` | Optional resolution cost. Choose from `[null, …eligible creature IDs]`; only payment runs `effects` (701.68b, 118.11–12). |
| `amass` | `count` u64, optional `subtype` | Use a recognized creature type; omission means Zombie (701.47d). Create a black 0/0 Army of that subtype if needed, then choose a controlled Army creature. Add counters and any missing subtype as a noncopiable modifier. Later effects in this resolution can use `"amassedArmy"` for the latest choice even if no counters were placed (701.47a–c). |
| `investigate` | — | Same Clue with an activated ability as `special` → `investigate` (701.16a). |

For shared poison, use the separate [Two-Headed Giant](multiplayer.md#two-headed-giant)
`team` operation with the same `apply` → `perform` → `proliferate` program.
There is no battlefield in that operation. For each poisoned team in team
order, choose each head (skip/select), then if both were selected choose
one of the two seats to receive poison. The proliferating player makes
all decisions. Apply at most one increment per team, respecting team
prohibitions and checking the shared loss threshold afterward (701.34b).

### Permanent subjects

- `adapt` with `count` (u64) proposes +1/+1 counters only when the permanent
  has none of that kind (701.46a).
- `explore` reveals the controller's top card. A land moves to hand without
  a draw. Otherwise propose a +1/+1 counter, even on an empty library. For
  a revealed nonland, index 0 keeps it on top and 1 moves it to the graveyard
  (701.44a–c).
- `connive` with `count` (u16; defaults to 1) draws through the
  replacement engine. Then the controller chooses up to that many cards,
  stopping only when the hand runs out. Each pick names a current hand ID;
  picks are in final graveyard order, top first. The counter proposal counts
  nonlands actually discarded, not cards drawn. Zero does nothing (701.50).

Use `exploreMany` or `conniveMany` with `subjects` instead of `subject`
for simultaneous instructions, for example `{"kind":"exploreMany","subjects":[{"object":4},{"target":0}]}`.
The first represented controller in APNAP order chooses a permanent by ID,
finishes its action and repeats with the remaining instructions (701.44d,
701.50c). A sole option needs no input. A retired battlefield identity
uses the controller captured at departure in this transaction; a departed
ability source can also use `lastController`. A target already illegal when
resolution began is skipped. No counter follows a zone change. Card checks
use the front face for double-faced cards and both halves for split cards.
An Explore decision includes the revealed card in `shown`.

### Support

`{"type":"perform","instruction":{"kind":"support","count":2}}` uses the
frame's entire declared target list, not resolution-time choices. Set the
ability's `targetKind` to `"creature"`, `minTargets` to 0 and `maxTargets`
to `count` (u8). Do not mix distinct target groups. A permanent ability
cannot support its own source. Each still-legal target receives one
+1/+1 counter proposal (701.41a, 608.2b). A trusted direct `apply` has no
targets. Use a stack frame or cast/activate to exercise targeted support.
A trigger whose entire program is Support selects distinct other creatures
as it goes on the stack. Pick `null` to stop before reaching the limit.

All counter changes use the existing replacement and post-command
state-based action machinery. Events report actions and proposed amounts;
use `change` events for amounts actually placed. The ordinary trigger queue
accepts `proliferated`, `populated`, `bolstered`, `supported`, `adapted`
(positive proposal), `explores`, `connives` and `amassed`. The last three
fire on completion even when steps were impossible; connive zero emits
nothing. `related` for those three is the exploring or conniving permanent
or chosen Army, not a successor object. A missing Army leaves no reference.

`judge_exceptions22` proves selection of the first represented APNAP seat
and the single shared-poison recipient from supplied selections. Rust
constructs those inputs, resolves choices, evaluates faces, tracks identities
and queues triggers outside the proof.

### Blight payments and references

```json
{"type":"perform","instruction":{"kind":"payBlight","subject":"controller","count":2,
 "effects":[{"type":"tap","subject":"blightedCreature"}]}}
```

The instructed player chooses, using current control and types. For positive
counts, `status.cantReceiveMinus` prohibits placement and excludes that
creature from payment. If no candidate remains, decline is automatic.
This is a resolution cost, not a casting-cost field or a generic `optional`
wrapper. Prevention or redirection by a replacement does not undo payment.
The latest Blight in this resolution binds `blightedCreature` to the
chosen identity, not a replacement recipient (701.68c). Decline, no choice,
a new resolution or departure leaves no usable reference. The `blights`
signal follows the counter attempt, before the paid branch and state checks;
`controlled` tests the player who blighted and `related` carries the choice
or null. Declining creates no such signal (701.68d).

## Additional actions

To exchange life totals with the player in the first target slot, declare
that target normally. Put this effect in the resolving program:

`{"type":"action","instruction":{"kind":"exchangeLife","first":"controller","second":{"target":0}}}`

| `kind` | Fields | Resolution |
| --- | --- | --- |
| `exchangeZones` | `subject` (owner), `first`, `second` | Each side is `{"zone":"hand"}` or e.g. `{"zone":"exile","cards":[12,13]}`. Omission selects all of that player's cards there; `[]` selects none. Hand, library, graveyard and owned exile sets may be empty. A missing, foreign or wrong-zone card cancels both legs. Choose library and graveyard order top-first. No commander or Attraction replacements. See the [attachment transfer case](#m22-exchange-and-play-exceptions) for singletons (701.12d–f). |
| `exchangeLifeStat` | `player`, `creature` (subjects), `stat` (`power` or `toughness`) | Freeze old life and evaluated stat, propose the life change and set the base stat in layer 7b. A life prohibition blocks both legs (701.12g). |
| `exchangeText` | `first`, `second` (creatures) | Exchange the typed rules text at layer 3, not printed names, stats or later grants. External layer registrations on either source are unsupported (701.12h). |
| `exchangeLife` | `first`, `second` (players) | Freeze both old totals. A lower player's `cantGainLife` prevents both legs. Otherwise propose the difference through the life replacement and trigger engine. Equal totals do not trigger or consume a replacement (701.12a,c). |
| `exchangeControl` | `first`, `second` (permanents) | Use current evaluated controllers. If either permanent is gone, or the controllers match, create no effects. Otherwise create two ongoing layer-2 changes with the same timestamp; neither object changes zones (701.12a,b). |
| `clash` | `subject` (player) | Choose a live opponent, reveal both library tops, then choose top (0) or bottom (1) in APNAP order. The `clash` event reports the winner, or `null` on a tie. A single revealed card beats an empty library even with mana value zero (701.30a–d). |
| `clashPlayers` | `players` (nonempty list of distinct live seats) | Clash among exactly those seats. All reveals are visible in `shown` before the first placement decision. Only a unique highest revealed mana value wins (701.30a,c,d). |
| `fateseal` | `opponent` (opponent of the frame controller), `count` (u16) | The frame controller inspects up to `count` cards, chooses top/bottom for each, then orders each group top-first. Non-inspected cards retain their order and identities (701.29a). |
| `recruit` | `subject` (player) | Draw through replacements, discard one card if possible, and create a white 1/1 Human Soldier only for a nonland discard. A prohibited draw does not cancel the discard (701.70a). |
| `learn` | `subject` (player) | Choose `decline`, `outsideLesson` when available, or one of the offered hand IDs to discard and then draw (701.48a). |
| `heal` | `subject` (permanent) | Remove all marked damage, not counters or deathtouch history (701.69a). |

**Scope.** `cantLoseLife` blocks life loss and positive life payments;
`cantLose` still means *cannot lose the game*. A life-total pair exchange with a redirect or change-of-kind
replacement for life gain/loss returns `unsupported` rather than evaluating a
potentially overlapping pair in sequence. Control exchange does not adjudicate an
attacked permanent changing controllers during combat. Both Clash forms compare
original revealed mana values (combined for split cards), emit `clashed` for
each participant and `wonClash` for a unique winner. The `"clashWinner"`
subject denotes that live player until the next clash or end of this
resolution, and no player on a tie or empty reveal.

### Outside Lessons

The trusted snapshot may supply `outsideCards`, for example
`[{"owner":0,"card":510,"front":{"name":"Study","types":["sorcery"],"subtypes":["Lesson"]}}]`.
Omitting it preserves the old `outsideLesson` → `unsupported` checkpoint.
An empty array means there are no candidates. Only owned instant or sorcery
Lessons qualify; Commander omits the supplied option (903.11). With multiple
matches the learner chooses among their physical card numbers in supplied
order. The chosen card is revealed, removed from the collection and given a
fresh hand object ID without a draw. Reveal triggers use the usual visibility
lifetime (701.20a); `view` never projects the outside collection. Keep raw
adjudication snapshots and chooser menus private.

Outside entries describe single faces, not tokens or game objects. The
caller supplies ownership and collection legality, not a tournament deck
check. Physical IDs must be nonzero and unique across the collection and
game, including merged and melded components. The combined limit is 4096.
`judge_mechanics` verifies the executed optional eligibility predicate,
decline/index mapping and owned spell-subtype predicate. Layer evaluation,
supplied facts, trigger timing, transfer and privacy are CLI-tested, not
proved by those kernels.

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
(608.2b). Use untargeted frames for these instructions. A selected branch
shares the current resolution's `blightedCreature`, `amassedArmy` and
`clashWinner` references in both directions. A later command does not.

Results mark the staged transaction irreversible for mana-retention handling.
Normal action rollback still applies on errors, missing decisions and
suspension. Repeated rounds consume fuel iteratively. More than eight active
random branch calls suspend at the representation limit, independent of fuel.
`src/judge_random.rs` specifies call matching, bounded face arithmetic and
the attained minimum in Verus; record ingestion, branch dispatch and replay
are Rust adapter behavior covered by `tests/judge_random.rs`, not a proof of
fairness or of the entire adjudication pipeline.

## Resource actions and payments

Use `{"type":"resource22","instruction":{...}}` either as an effect or as
one entry in a cast or activation cost's `special` array. For example:

```json
{
  "cost": {"generic":1},
  "additional": [{"special":[
    {"type":"resource22","instruction":{"kind":"collectEvidence","count":5,"link":1}},
    {"type":"resource22","instruction":{"kind":"waterbend","generic":2,"required":[0,1,0,0,0,0]}}
  ]}],
  "effects": [{
    "type":"resource22",
    "instruction":{"kind":"ifCollected","link":1,"effects":[
      {"type":"change","subject":"controller","kind":"gainLife","amount":1}
    ]}
  }]
}
```

With eligible permanents 3 and 5, `proposal` can be
`{"additional":[0],"waterbend":[[3,5]],"payment":[1,1,0,0,0,0]}`.
This still requires one ordinary generic and one fixed-lane mana. Choose
graveyard cards via the command's `choices`, not `specialObjects`.
Each resource entry takes one [payment-order slot](decisions.md#paying-selected-costs-and-reversing-an-illegal-play)
and consumes **no** `specialObjects` ID. The shared mana slot includes
Waterbend mana. Restrictions and eligibility are checked before committing;
all resource slots must precede mills. A failed play discards speculative
records, designations, taps, moves and triggers under the same reversal
contract as other ordinary costs.

| `kind` | Cost instruction | Effect instruction |
| --- | --- | --- |
| `behold` | `quality` and `link` (u16). Choose a matching hand card first in the options list, then matching controlled permanents. Only a hand choice reveals, through the paying frame's lifetime while the same card remains in hand. | `quality` and optional `effects` on success. `ifBeheld` takes `link`, `quality` and `effects`, testing the paying frame's frozen characteristics, not the object's current zone or face (701.4a–b). |
| `collectEvidence` | `count` (u64 threshold) and `link`. Exile distinct cards of the payer's graveyard; once their total mana value suffices, `null` first allows stopping. | `count`, optional `effects` on success, and `optional:true` to offer decline/accept **only** if payable. `ifCollected` runs `effects` for the paying frame's matching `link` (701.59a–c). |
| `forage` | Choose `exileThree` if available, then controlled Food sacrifice options. Pick individual graveyard cards only while the subset is not forced. | Same, with optional `effects` on success (701.61a). |
| `exert` | Exert the source permanent, without tapping it. | `subject` identifies a permanent. Repeated actions expire together during the acting player's next actual untap step, regardless of current control (701.43a–c). |
| `harness` | Mark a previously unharnessed source permanent. | `subject` identifies a permanent. Repeating has no effect. `ifHarnessed` takes `subject` and `effects`. The marker is not copied or removed by losing abilities; a new zone identity starts unmarked (701.64a–b). |
| `waterbend` | `generic` and optional six-lane `required`. `proposal.waterbend` lists tap-ID arrays in locked Waterbend order, not payment order. Missing trailing arrays mean no taps. | Same cost fields, plus optional `taps`, `payment`, `manaSources` and success `effects`. Each payment generates one `waterbend` signal, including all-mana payments (701.67a–c). |

For the attack option (701.43d), give the creature keyword `exertOnAttack`,
set `exert:true` on its attack entry and put an `exertedAttacker` trigger on
that creature. This signal is restricted to the paying attacker. Ordinary
exert effects do not fire it. This models one option per attacker, not
several independent paragraphs granting that option.

The frame controller acts. Behold qualities use `{"type":"creature"}`,
`{"subtype":"Dragon"}`, `{"color":1}`, `"colorless"` or `"everything"`.
Use distinct links within each payment kind. Direct action success branches
do not write cast records. This is not arbitrary text matching, an Infinity
ability implementation, or a search for payable opponent-selected modes.
Waterbend uses concrete mana amounts and the existing fixed-lane mana
abilities, not arbitrary mana symbols. The trusted host supplies legal
action proposals; an invalid explicit payment is not an automatic decline.

[`judge_resource22.rs`](../src/judge_resource22.rs) proves the evidence
deficit step, Waterbend eligibility predicate and per-component substitution
bound. Gathering candidate objects, reading layers, scheduling payment and
dispatching triggers remain adapter behavior exercised by the
[CLI tests](../tests/judge_resource22.rs).

## Status and scaling actions

`status22` instructions pair a normal resolution `subject` with a typed
`action`. For example, the following effect triples the targeted creature's
power until cleanup. It samples evaluated power **at resolution**, even when
negative, and adds twice that value in layer 7c; later base-setting effects
do not change the sampled bonus.

```json
{"type":"status22","instruction":{"subject":{"target":0},"action":
  {"tripleStats":{"power":true,"toughness":false,"untilEnd":true}}}}
```

| Action value | Subject and behavior |
| --- | --- |
| `{"doubleStats":{"power":true,"toughness":true}}`, `{"tripleStats":{…}}` | Creature. Supply both Boolean fields; `untilEnd` defaults to false (ongoing for the same identity). Signed increments are independent (701.10a–c, 701.11a–c). |
| `"doubleLife"`, `{"doubleMana":1}` | Player. Double signed life by gaining or losing through change replacements; double just the specified existing mana lane, 0–5 (701.10d,f). |
| `{"doubleCounters":"plus"}` | Add the existing quantity through the counter engine; `plus`, `minus`, `loyalty`, `defense` on a permanent or `poison` on a player. No unmodeled counter kinds (701.10e). |
| `"doubleDamage"` | Object as **damage source**, not recipient. Install a mandatory replacement for its damage this turn. Orders with prevention/other replacements; does not create a second damage event (701.10g). |
| `"goad"` | Creature. Each distinct goader adds attack and player-preference requirements; compare the whole declaration with the best score under represented restrictions, range, teams and attacker limit. Repeating the same goader adds no requirement (701.15a–d). |
| `"detain"` | Permanent. Prevent attacks, blocks and activation, including mana abilities used for payment. Does not counter existing stack frames or stop the object from paying another source's costs (701.35a). Each player's detain and goad expire when that player's next turn begins, including extra turns. |
| `"regenerate"` | Permanent. Add one shield until cleanup. On destruction, tap, remove marked damage and remove the object from combat. Never replaces sacrifice, zero toughness or other non-destruction moves. Evaluated `staticRegeneration` replaces each destruction; `cantRegenerate` bars application, not shield creation. Choose `static` or `shield`, in that order, when both apply (701.19a–c). |
| `{"monstrosity":3}` | Permanent. If not monstrous, propose counters and save the resolved count in `monstrousCount`, even for zero or modified placements. The marker is not copiable (701.37a–c). |
| `"suspect"`, `"clearSuspicion"` | Suspect a creature once; clearing works on any suspected permanent. Suspicion grants menace and can't-block in layer 6 with a timestamp. Later ability removal can remove those grants without clearing the designation. Neither grants nor designation are copiable (701.60a–d). |
| `{"endure":3}` | Permanent's evaluated controller chooses `spirit` (index 0) or `counters` (1). Create one white N/N Spirit through normal token entry or propose N +1/+1 counters, never both. Zero does neither and requests no decision (701.63a–b). |

For `monstrosity` and `endure`, a count can also be `"announcedX"` from a
variable spell/activation or `"monstrousX"` from the frame's **source**.
The latter reads that source's stored number, not its surviving counters;
the source's departure snapshot is used if it has left. A missing value
returns `unsupported`. A departed
`"source"` enduring a known positive count uses its last controller for
the token branch. There is no general expression language.

For battle protectors and attack costs see [combat declarations](combat24.md).
Damage doubling is unavailable in limited-range games, and competing
simultaneous finite prevention pools retain the existing shield restrictions.
Bounded arithmetic cannot wrap; capacity failures and missing choices roll
back the current command. Designations reset with battlefield identity.

[CLI cases](../tests/judge_status22.rs) exercise declaration rejection,
counter replacement, destruction, cleanup, and choice replay. The
[Verus kernel](../src/judge_status22.rs) proves the signed increments and
per-attacker goad score. Overall declaration maximization, replacement
ordering, serialization, and turn progression are tested Rust behavior,
not verified by those arithmetic proofs.

## Dungeons, Attractions, Contraptions and the Ring

Use `{"type":"variant22","instruction":{"kind":"venture","quality":"deep"}}`
in a v8 effect program. The actor for all five actions is the frame controller.
Per-player state lives under `players[i].variant22`. Omit it in games not using
these actions. A trusted snapshot supplies printed programs, choices of game
materials and random records; no English card-name lookup is performed.

| Instruction `kind` | Required input and outcome |
| --- | --- |
| `assemble` | `object`: the supplied owned Contraption in command. Choose a sprocket (options 1, 2, 3); the object enters the battlefield with a fresh ID and records `status.sprocket`. CR 701.45a defers set mechanics: this is the supplied assembly instruction, **not** Contraption deck setup, cranking or scrapyard rules. |
| `venture` | Optional `quality`. Initial selection is from the controller's `dungeons`; `requiresQuality:true` excludes a dungeon from an unqualified start. Room 0 is the top. Subsequent ventures choose an outgoing edge, ignoring quality until a new dungeon is selected. Room effects become independent triggered abilities. Venturing from the bottom completes immediately; otherwise completion waits for all that dungeon's room abilities to leave the stack (309.6–7, 701.49a–d). |
| `open` | `attractionDeck` is the controller's top-first list of **object IDs** for Attractions in command. An absent deck is illegal; an empty deck does nothing. Ordinary opening uses battlefield entry and then signals `opened`. A persistent player `openReplacement:"prevent"` leaves the top in place; `"exile"` moves it to exile. Neither signals `opened`. This is an already applicable replacement profile; competition with other entry replacements is unsupported (701.51a–c). |
| `roll` | `die` is an adjudicator-supplied natural d6 face. Matching controlled Attractions each signal `visited`. Put `lights:[2,4,6]` and `triggers:[{"event":"visited","itself":true,"effects":[…]}]` on a face. A visit does not immediately resolve that program. A copy uses its evaluated lights and abilities. On entry to precombat main, an active player controlling any Attraction uses the next value from their private `turnRolls` (505.5, 701.52a, 718.4). An absent record returns `unsupported`; invalid faces are never clamped. This path does not discover die modifiers, substitutes or rerolls. |
| `tempt` | Creates one emblem identity before the first bearer choice, increments its `times`, and signals `tempted` even with no eligible creature. Offers controlled creatures only. `{"ringBearer":0}` as an effect subject selects seat 0's current bearer. The designation is independent of copiable values; the bearer is legendary and rejects stronger blockers. At two, three and four temptations the emblem respectively triggers attack loot, a delayed blocker sacrifice, and loss of 3 life by each opponent on combat damage to a player (701.54a–e). |

For example, `{"dungeons":[{"quality":"deep","rooms":[{"next":[1,2],"effects":[]},{"next":[2],"effects":[]},{"next":[],"effects":[]}]}]}`
is a player's `variant22` value. Room indices must be in topological order;
all rooms must be reachable, and only the last room can be terminal. `current`
contains the command-zone dungeon's `source`, `dungeon` and `room`; re-entry
allocates a new source so old stack frames do not delay the new completion.
The command-zone dungeon and Ring emblem are typed records, not ordinary
movable `objects`. Outside-game choices are limited to the supplied pool.
`completedDungeon`, `opened`, `visited` and `tempted` use the shared trigger
matching and APNAP stack ordering. Missing answers roll back the full command.

Supply an already prepared Attraction deck. Deck legality, pregame shuffle
and external replacement applicability are not checked here. A nontoken
printed Attraction uses command instead of a graveyard, hand, library or
stack destination; such a card is not part of `attractionDeck`. Unopened deck
objects are hidden in `view`; `adjudicate` is a private host response.

[`src/judge_variant22.rs`](../src/judge_variant22.rs) proves that the visit
predicate accepts exactly d6 faces and matches exactly the supplied lights.
[`tests/judge_variant22.rs`](../tests/judge_variant22.rs) exercises the Rust
adapter, turn advancement, stack resolution, choices and rollback, rather
than treating those as properties established by the lookup proof.

## Face, physical-card and zone identity (`identity22`)

Use `{"type":"identity22","instruction":{"kind":"incubate","count":3}}` inside
an effect list. `subject`, `first`, `second` and entries of `subjects` use the
normal v8 `Subject` format. An `object` subject is an **object ID**, not the
persistent `card` number. Read the `state` for physical cards and the
`evaluated` battlefield for current characteristics.

| `kind` | Fields | Result |
| --- | --- | --- |
| `convert` | `subject` | Turn a double-faced permanent to its other face without changing its ID, counters or attachments. Transform and convert share the self-ability epoch check. Face-down objects, absent backs, instant/sorcery destinations, meld cards and `status.cantTransform` do not turn. A `changesFace` trigger can filter the **new** characteristics with `into`, e.g. `{"type":"creature"}` (701.27f, 701.28a–g). |
| `enterConverted` | none | On a resolving front-face-up double-faced permanent card spell, enter with the back already up, or move to the owner's graveyard for an instant/sorcery back. Not a battlefield conversion or a face-up event (701.28h). |
| `meld` | `first`, `second` | After the instruction that exiles the cards, supply the two current exile identities. The matching, same-owner physical halves enter as one new object; tokens, duplicate roles and mismatches do not meld. The primary half's front remains stored; `evaluated` uses the combined face and sums front mana values. Leaving splits the permanent into two fresh objects with their original card numbers and fronts (701.42a–c, 713.5c, 713.6, 713.8). |
| `incubate` | `count` (u64) | Create a colorless Incubator artifact token with the specified counters **as it enters**. Its real `{2}` activation goes on the stack and transforms that same token to its colorless 0/0 Phyrexian artifact creature back (701.53a–b). |
| `airbend` | `subjects` (array) | Exile distinct permanents/spells. Tokens get no casting permission. A card's owner may opt into the `{2}` alternative by sending `proposal.airbend:true` with normal `payment`. Timing, prohibitions, increases, reductions and additional costs still apply. A further move, even exile to exile, ends this grant. `airbends` is one player signal per nonempty successful instruction, not one per card (701.65a–b). |
| `earthbend` | `subject`, `count` (u64) | On a spell/ability use a `controlledLand` target and its target slot. Add creature and haste, set base P/T to 0/0, put counters, and emit `earthbends` when scheduling the return. Death or exile queues a **stack ability**, not an immediate return. It tracks the new object and returns it tapped under the original ability controller if still there. A token cannot return (701.66a–b). |
| `assimilate` | `subject`, optional `link` (u16) | Gain control of the permanent or put a permanent card onto the battlefield under your control with a counter. Both become Borg artifact creatures; preserve other card types and noncreature subtypes, replace creature types. An optional printed-ability link records the pair `(frame.source, link)` on the affected permanent. A layer selector `{"assimilatedWith":{"source":1,"link":3}}` matches only those incarnations, not every card sharing the same name or owner (205.1b, 701.72a–c). |

**Meld layout.** On the physical objects, use `meld:{"pair":31,"combined":{...face...}}`
for one role and `meld:{"pair":31}` for its counterpart. This is trusted
printed-layout input, not Oracle recognition or a name-based lookup. Both
halves must be distinct real cards, and the instruction's controller must be
their owner. `status.melded` stores the other physical half, not a second
live battlefield object. The owner orders a split in graveyard/library;
the exiling player orders the exile timestamps. See `splitMeld` for the
two fresh IDs. Airbend gives the owner a permission on **each** exiled card.

**Limits.** These are explicit instructions, not a parser for printed text.
Apply `meld` to post-exile IDs; it does not exile the pair itself. Either
half can be a commander. See [face-action exceptions](#face-action-exceptions-m22)
for split destinations, public successor tracking, transform or convert
entry, and copies. The engine does not infer arbitrary trigger conditions.
Without `state.batchChoices:true`, Incubate stops on a positive counter
placement with a registered plus replacement, and multi-object Airbend stops
on leave-sensitive observers or registered layers. Copied stack spells and
Airbend casts with conditional `selection` costs remain unsupported.
The composite entry instructions use normal v8 entry and SBA restrictions.

**Opt-in batch interactions (`batchChoices:true`).**

- Incubate applies normal entry control/copy replacements, then submits its
  counter placement to the v8 change engine before observing entry. The
  affected controller orders eligible replacements; unrelated target IDs,
  absent replacement sources and zero placements do not consume a rewrite.
  This is not a general ordering model for nested counter-producing entry
  replacements (`nestedEntryCounterReplacement`).
- Airbend takes one evaluated predeparture battlefield for every leave
  observer, including an observer or continuous-effect source that leaves
  with the other objects. Delayed and ordinary triggers see the distinct
  departures; only the resulting exile of at least one object signals
  `airbends`. `airbent.details.spells` counts distinct spells actually
  exiled, not the number of subjects, component cards or stack abilities.
  The `objects` list contains successful old IDs; `exiled` holds successors.
- Optional `state.airbendReplacements` describes replacements **only for
  this action**, not all exile events. For example,
  `{"id":8,"source":1,"target":2,"zone":"hand","optional":true}` can
  replace Airbending current object 2 while object 1 is on the battlefield.
  `source` may be omitted for an independent effect; supported destinations
  are `hand` and `graveyard`. Before anyone moves, affected controllers in
  APNAP order choose among competing registrations. Declining an optional
  effect leaves the other choices available. A changed destination is no
  longer an exile event and grants no casting permission. If several cards
  instead enter one graveyard together, their owner orders them top first
  using the new object IDs (`404.3`). Limited range
  and arbitrary replacement predicates are not supported.
- Earthbend tracks every successor of a separating merged land in graveyard
  or exile. A single return ability brings only its still-current nontoken
  components back together, tapped under the original ability controller
  (subject to normal entry replacements). Moving even one component exile
  to exile breaks tracking for that component alone. This does not enable
  melded permanents with multiple related cards.
For `apply`, the adjudicator may supply an already-selected Earthbend object;
use the targeted spell/ability form for announcement and targeting legality.
Assimilation links must be supplied by the adjudicator; the engine neither
infers printed ability pairs nor selects linked objects by name.

`src/judge_identity22.rs` proves the eligibility predicates actually used for
meld halves and owner-only Airbend casts. The zone moves, layers, entry order,
trigger/stack behavior and rollback are Rust adapter behavior exercised by
`tests/judge_identity22.rs`, not consequences of these two proofs.

## Manifest, cloak, manifest dread and discover

Use `"type":"hidden22"` with a tagged `instruction`. `subject` identifies
the **player performing** the keyword, not necessarily the frame controller.
For example, this effect has player 1 privately choose a card from their top
two; the host answers the decision on the command resolving the effect:

```json
{"type":"hidden22","instruction":{"kind":"manifestDread","subject":{"player":1}}}
```

- `manifest` and `cloak` require `cards:{"top":2}` (a u16 count from that
  player's library) or `cards:{"card":{"object":8}}` (one designated card;
  a target slot or related object also works). Entries happen one at a
  time. Each gets a fresh battlefield ID, retains its physical card/owner,
  and is already a blank 2/2 when entry replacements and triggers run.
  Cloak adds `wardTwo`. `players[p].cantEnterFaceDown:true` models a
  prohibition for that player's entry: no move, face change or identity
  change occurs. This is not a general prospective static-effect evaluator.
- `manifestDread` looks only at available cards, requests the performing
  player's manifest selection if necessary (`shown` includes the looked-at
  faces for that chooser only), and puts **all** looked-at
  cards that did not become manifested into the graveyard. `manifestedDread`
  is a trigger signal after completion, even on an empty library.
- Snapshot `status.concealed` records `manifest` or `cloak` while down. Both
  origins and visible characteristics are public; the front/back of the
  down permanent are inspectable by its current controller, not its owner
  by default. Use `view`, not trusted `adjudicate` events, state, or private
  choice lists, for player projection.
- Use `{"type":"face","instruction":{"kind":"turnUp","object":10,
  "route":"printed","payment":[1,0,0,0,0,0]}}` for the priority special
  action. The physical creature card must have an explicit `front.manaCost`
  (`required` six lanes and/or `generic`; `{}` means zero, omission means no
  printed cost). The `morph` (default) and `disguise` routes instead use the
  matching cost on the would-be face-up characteristics. Paying preserves
  the permanent's ID, clears its origin, and can trigger `turnedFaceUp`.
  Use `turnFaceUp` as a **hidden22 effect** for a forced uncover of these
  origins: an instant or sorcery front is publicly revealed but stays down.
- Ward from cloak triggers when an opposing spell or ability is announced
  with the target or reselected to newly target it. It waits on the stack.
  On resolution the opponent can decline, pay two from the pool, or use
  represented tap-for-mana abilities. A spell is bound by its stack-object
  ID; an ability gets its own `wardKey`, distinct even from another activation
  of the same source. Countering an ability does not move its source.
- `discover` takes a u64 `limit`, optional casting `proposal`, and a trusted
  `permutation` of the **remaining exiled cards** (destination-to-source
  indices in exile order, omittable for zero or one). The permutation is a
  record of randomness, not the player's reorder choice or proof of fairness.
  The decision is hand first, cast second, with no cast option for `cantCast`.
  An invalid casting proposal does not silently take the card into hand:
  replay the action choosing hand. The cast happens from exile during
  resolution, without priority or a lasting permission; it waives only the
  base cost, checks the actual resulting spell against `limit`, keeps other
  costs/restrictions and produces a normal spell on the stack. No other
  alternative cost or nonzero X can be combined with the free cast.
  `proposal.backFace:true` selects the back of an explicitly `modal:true`
  object with a `back` descriptor; a generic `back` alone is not permission.
  This casting choice is separate from a later transform or convert
  instruction, which may also affect a modal permanent (712.3, 712.8b).
  `discovered` triggers after the randomized bottom moves even on a miss.
  `related` is the card's current object ID when the final exiled card met
  the mana-value test of 701.57c (including a final qualifying-value land).

Discover, an indexed alternative, airbend and mutate are mutually exclusive
alternative costs (118.9a). The executed predicate in `src/judge_stage22.rs`
checks only that at most one is selected. Ordinary additional costs still
apply. For a supported split instant/sorcery, discover checks the combined
mana value in exile, then `proposal.half` chooses the spell on the stack.

**Limits.** These instructions do not synthesize Oracle text, Adventure
casting profiles or unmodeled mana symbols. For disguise casting, use
[the separate casting proposal](origin23.md). Use
`turnUpPaid` for supported fixed nonmana morph and disguise costs.
Concealment accepts actual cards in
nonbattlefield, nonstack zones, not arbitrary permanents or stack frames.
Random records and private decisions belong to the trusted replay host.
The executed Verus predicates in `src/judge_hidden22.rs` check the discovery
threshold and printed-route eligibility; existing payment, permutation,
zone-identity and turn-up kernels check their respective operations. The
integration tests in `tests/judge_hidden22.rs` exercise the adapter and
projection; these are not proofs of the entire CR sequences.

## Multiplayer choices and disclosures

Use `{"type":"choices22","instruction":{...}}` in an `apply`, a spell,
an ability, or a trigger. Selected branches run in the **same resolving
frame**: `controller` is still the spell or ability's controller, targets
use their initial legality check, and state-based actions do not intervene
between branches. Missing answers roll the command back. Replay the full
prefix, including earlier players' answers. A forced choice consumes no
index.

### Ballots and villainous choices

```json
{"type":"choices22","instruction":{
  "kind":"vote","start":2,"extra":[{"player":2,"count":1}],
  "options":[
    {"choice":{"label":"renew"},"effects":[{"type":"change","subject":"controller","kind":"gainLife","amount":2}]},
    {"choice":{"object":12},"effects":[]}
  ],"tie":[]
}}
```

`start` must be live. Everyone still in the game votes, rotating from
that seat in turn order. An `extra` entry supplies a player's **net
additional** votes. All their votes form one ballot before play passes to
the next voter. `choiceRequired.options` shows the alternatives and all
*completed* ballots; a partial multi-vote ballot is not shown to the next
voter. Each option is a distinct label, existing object ID, or signed
`number`. A unique plurality executes that option's `effects`; a tied
plurality executes `tie`. `voteResult` reports counts in option order.
Only an actual ballot emits `voted` and raises the `voted` trigger signal,
once per voting player (701.38a–d).

For `kind:"villainous"`, supply `players`, one record per affected live seat:

```json
{"player":1,"additional":1,"branches":[
  [{"type":"sacrifice","player":1,"subject":{"object":12}},
   {"type":"change","subject":{"player":1},"kind":"loseLife","amount":1}],
  [{"type":"discard","subject":{"player":1},"count":2}]
]}
```

Options `A` and `B` are always offered. Each participant finishes one
branch, including its feasible parts, before any repeat or other player's
decision. Here seat 1 chooses twice. `additional` is the **supplied net
replacement result**, not a replacement that the engine discovers.
Participants act in active-player/nonactive-player order, not array order.
Bind affected players explicitly in each branch; `sacrifice.player`
defaults to the frame controller. A missing permanent is not sacrificed
but the life-loss instruction still runs. An `unsupported` effect is not
treated as impossible: its result rolls the command back (701.55a–d).

### Time counters and loyalty

- `{"kind":"timeTravel","subject":"controller"}` offers `skip`, `add`,
  `remove` for each eligible object in snapshot order. Candidates must
  have positive `status.time`: permanents under the player's evaluated
  control, or owned face-up exiled cards with the supplied `"suspend"`
  keyword. Choose all directions before they take effect. Additions use
  the ordinary `time` counter replacement pipeline; removing the last
  counter makes the card ineligible for the next time travel. This does
  not implement the suspend special action, upkeep, or triggered casting
  under 702.62a (701.56a, 702.62b).
- `{"kind":"empowerJace","subject":"controller","count":3}` looks for
  controlled tokens of type `planeswalker` and subtype `Jace`, not a
  card name. If none qualify it creates the blue zero-loyalty token,
  then checks the field again and chooses among qualifying tokens before
  proposing loyalty counters. Its two activations use ordinary stack
  programs: `loyaltyDebit:1` to surveil 1 or `loyaltyDebit:3` to draw.
  Both require sorcery timing, enough counters, and no previous loyalty
  activation of that permanent this turn. `status.loyaltyTurn` is a turn
  number, not a controller-specific flag (701.71a, 606.3–4, 606.6).

### Showing a card

`{"kind":"reveal","card":{"object":12},"during":[...]}` shows the card
to all players without moving it. A repeated reveal is a new reveal.
`viewer:1` instead makes this a private look by seat 1 and does not raise
`revealed`. `during` scopes the dependent part of the resolving effect.
A choice prompt has an optional `shown` array containing displayed faces
for **that chooser**. The adjudication receipt itself is trusted data;
never forward the full state, event stream or another seat's prompt.

A special cost `{"type":"revealHand","kind":"artifact"}` uses a
`proposal.specialObjects` ID naming an artifact in the payer's hand;
omit `kind` for any card. The paid cost and supported hidden-zone
activations keep the card visible while their stack frame exists.
Frames produced by a `revealed` trigger also retain that permission,
including while the controller orders those triggers and chooses targets.
Forcing a manifested or cloaked instant or sorcery face up reveals it
without turning it face up. The controller reveals it for that instruction;
its owner reveals it on departure. Both events can trigger listeners.
Choosing a hand card for `behold` raises the same signal (701.4a);
choosing a permanent does not. If a reveal trigger targets an opposing
cloaked creature, its ward trigger is a separate frame and does not
inherit the disclosure. See `tests/judge_stage22.rs` for the combined
CLI cases, including rollback on competing casting costs.
The v8 `view` projection exposes the card while any such permission
remains. A zone change retires the old identity. Reordering a library
card **while a disclosure is active** retires its old object ID without
moving the physical card to another zone (701.20a–e).

**Limits.** These are normalized adjudication programs, not Oracle-text
parsing. The ballot policy here is plurality/tie, not arbitrary formulas
over voter history. There is a representation limit of 64 vote options
and 64 total votes. Limited-range games return `unsupported` for these
instructions. Mode-local grouped-target rebinding does not support a
`choices22` instruction; prebound frame targets and normal untargeted
programs do. Loyalty debits do not model positive symbols or arbitrary
loyalty-cost modifiers. Disclosure scopes do not model continuous
“play with … revealed” effects or a separate announcement-time priority
window. Verus checks the executed eligibility and loyalty-debit kernels
in `src/judge_choices22.rs`; transaction ordering, visibility and
branch composition are CLI-tested in `tests/judge_choices22.rs`.

## Mill references and simultaneous library actions

Use `{"type":"lib22","instruction":{...}}` in an effect program. For example,
`{"kind":"mill","subject":{"player":1},"count":1,"follow":"gainManaValue"}`
with `{"id":20,"kind":"mill","rewrite":{"multiply":2}}` in the state's
`replacements` mills up to two cards and gives the frame controller life
equal to their combined mana value. These extensions are separate from the
single-player `special` profile above.

- **701.17b:** `optional:true` lets the subject decline or accept only
  when the original count fits. An `optional` effect containing only an
  ordinary `mill` also suppresses an impossible choice. A mandatory mill
  takes as many as available. Effect mills, including ordinary `mill`,
  enter the shared replacement engine before the move. This does not
  change mill cost eligibility, payment or reversal, or decide whether
  arbitrary compound optional programs are possible.
- **701.17c:** `destination` is the supplied net destination for the batch:
  `graveyard` (default), `exile` or `hand`. Each movement returns a fresh
  object; only successors actually in public zones are available to the
  immediate `follow`. There is no tracking by physical card after another
  move, discovery of destination replacements or mixed per-card routing.
- **701.17d:** `gainManaValue` records each printed mana value (combined
  for split cards) and applies the checked sum as one replaceable gain.
  `permitCast` grants the controller ordinary casting permission this turn
  for each supported successor; it does not allow land plays. `returnEach`
  puts all public results into their owners' hands. `returnOne` lets the
  controller choose one fresh ID, not the player ordering the graveyard.
  One follow-up per instruction; no arbitrary expressions or later lookup.
- **701.22c:** `{"kind":"scry","players":[1,0],"count":2}` snapshots each
  owner's top cards, collects private top/bottom and ordering decisions
  in active-player-first turn order, then repositions all cards before
  signaling `scried` for each player. Zero has no event.
- **701.23i:** `{"kind":"search","players":[1,0],"filter":"any","count":1}`
  uses that same snapshot and decision order. `portion` and `reveal` work
  as for `searchMany`. Picks stay private until everyone has chosen.
  Each library signals `searched`, even on failure. Only own libraries,
  the same search criteria for all seats and hand delivery are supported;
  no implicit shuffle. Both groups take distinct live seats, not teams.
- **701.23j:** `{"kind":"searchOutside","subject":"controller","filter":"any"}`
  offers `null` and matching owned cards from `outsideCards`, including
  their faces only in the chooser's options. A pick enters hand with a
  fresh identity; `reveal` defaults to false. No library signal or draw.
  A missing pool is unsupported, an empty pool yields no find, and ordinary
  Commander imports are prohibited. No Commander-specific exemptions,
  tournament eligibility checks or subtype filters on faces with definitions.
- **701.24f:** `{"kind":"shuffle","subject":"controller","permutations":[[1,0],[0,1]]}`
  records one full private permutation per simultaneous effect on the
  same library, composed in supplied order. Only after the final order
  is established does each effect signal `shuffled`, including for empty
  or singleton libraries. Supply at least one witness. A bad witness
  rejects the group. The host supplies entropy; no pile shuffle is implied.

The host must protect the full adjudication receipt, replay answers and
private permutations. Limited-range games and grouped mode rebinding are
outside `lib22`. `src/judge_lib22.rs` verifies the executed addition step
including overflow, not the selection of answers. The existing inverse
check validates each shuffle witness. `tests/judge_lib22.rs` exercises
the CLI, including prompt isolation, triggers and rollback.

## M22 exchange and play exceptions

These extensions supersede the front-land and attachment limits above.
The following `kind` examples go inside `{"type":"action","instruction":…}`.
Subjects use the resolving frame. A `target` is a slot in an explicitly
announced target group, not a search for any matching object. These three
forms also bind mode-local slots, including optional omitted slots.

* **701.12e.** `{"kind":"exchangeZones","subject":"controller","first":{"zone":"battlefield","card":{"target":0}},"second":{"zone":"graveyard","card":{"target":1}}}`
  exchanges one attached permanent and one card of the same owner from hand,
  graveyard, exile or library, in either direction. Use `card` (a subject)
  instead of `cards` (IDs) to name one member. The incoming card enters
  under the named owner's control before replacements. The old object host
  is fixed, not targeted anew. Check the new Aura, Equipment or Fortification
  after entry replacements and before entry triggers. A failed link cancels
  both moves, including departure triggers, not other instructions. No
  player hosts, composite permanents, commander or Attraction routing, or
  multi-card battlefield exchanges. This is not a general simultaneous
  battlefield transition engine.
* **701.12g.** `{"kind":"exchangeNumbers","first":{"power":{"target":0}},"second":{"toughness":{"target":1}}}`
  accepts any ordered pair of `life` (player), `power` or `toughness`
  (creature) subjects. Life pairs and mixed pairs reuse `exchangeLife` and
  `exchangeLifeStat`, including life prohibitions, replacements and triggers.
  Creature components use the same evaluated snapshot and layer 7b sets;
  counters and later modifiers still apply. Missing endpoints or an aliased
  stat do not create one-sided effects. This does not implement the layer 7
  switch operation, arbitrary numeric expressions or counter exchanges.
  The overlapping life-packet restriction above still applies.
* **701.18a.** For a modal land back use
  `{"actor":0,"action":{"type":"play","card":2,"proposal":{"backFace":true}}}`.
  No spell payments or targets accompany a land. With priority, ordinary
  timing and land allowance still apply. Outside one's own hand give an
  explicit `state.permissions` entry such as
  `{"actor":0,"object":2,"zone":"exile","play":true,"turn":2}`.
  `play:true` extends a casting grant or prohibition to land plays;
  cast-only access, flash and timing-only grants cannot authorize them.
  Conditions apply to the selected face. The selected land face is visible
  to entry replacements and resets on departure. A normal `move` grants
  neither a play nor a back-face choice.
* **701.18b.** `{"kind":"playCard","mode":"play","player":"controller","card":{"target":0},"zone":"graveyard","optional":true,"proposal":{"backFace":true}}`
  instructs the specified player to play that incarnation during resolution.
  `mode:"cast"` permits spells only. Supply the actual spell `proposal`
  (default `{}`), including modes, targets, payments and any mana sources.
  `withoutManaCost:true` replaces only the base cost and excludes competing
  alternatives and nonzero X. `optional:true` asks that player to decline
  (0) or accept (1); it does not search for a legal proposal. The named
  card must still be in hand, graveyard, exile or library. No inferred
  selection from hidden zones, permission duration, or general cost search.
  An instructed land ignores phase and stack, not active turn or allowance.
  A spell uses the casting pipeline without an intervening priority window;
  the outer frame finishes first. Unavailable access or stale subjects skip
  the instruction. An invalid supplied proposal rejects the enclosing
  command. This does not provide **701.18c** continuous play-with rules
  or interpret historical wording (**701.18d–e**).

`src/judge_exchange22.rs` verifies the signed stat-pair plan and both land
timing windows from supplied facts. Face and subject selection, host legality,
staging, choices, costs and event ordering are Rust adapter responsibilities
exercised through the CLI in `tests/judge_exchange22.rs`.

## Counter an ability

Use `{"type":"counterAbility","index":1,"source":7}` in a trusted effect
program to remove an ability or trigger at slot 1, the second entry from the top. The zero-based index counts **all** stack entries at
execution, including spells. The source is the object's ID at activation
or triggering. A spell slot, stale index or different source rejects the
instruction. The engine never moves the source or refunds costs (701.6a–b).
For a spell, use `counter` with its object subject instead.

This uses the same position convention as ability retargeting, not a
persistent target handle. The caller supplies the current position, including
when one source generated several abilities. The Verus kernel checks index
and source agreement and proves ordered removal on the actual stack; the
Rust adapter supplies the source and spell flag.

## Face-action exceptions (M22)

These extensions supersede the narrower `identity22`, `hidden22` and M21
limits above for the following profiles only.

- **701.27h.** `{"transformed":true}` is a selector for layers and
  `changesFace.into`. It tests the current physical orientation of a
  face-up double-faced battlefield card or token, not `transforms` history
  or a copied name. A melded or M21 merged host does not qualify. M21
  still excludes double-faced pieces in a mutate pile (731.2i).
- **701.27i.** Put `"asTransforms":{"plus":2}` on the destination face
  to place that many +1/+1 counters during either transform or convert.
  The shared turn checks the epoch once, projects copy/text/ability layers,
  applies the counter adjustment, then checks combat and observes the
  changed face. This is not an independent trigger, a second turn, an
  entry ability or an interpreter for arbitrary replacement programs.
- **701.27j, 701.28h.** `identity22` instructions `enterTransformed` and
  `enterConverted` act on a resolving, front-up double-faced permanent
  spell. Use `{"kind":"copyFrontSpell","subject":{"object":10}}` while
  that spell is on the stack to copy both faces and the announced frame
  under the instruction controller. `status.spellCopy` marks the copy;
  it is not cast. It becomes a double-faced token on entry. For an instant
  or sorcery back, both originals and copies move to their owner's graveyard
  instead; only the copy then ceases at the state check. Back-up entry
  sets orientation before entry processing, without incrementing the epoch
  or firing `changesFace`. The copy instruction excludes targeted spells,
  outstanding reveal commitments, face-down/back-up spells and single-face
  `status.copy` overrides. It does not implement general stack copying,
  retargeting, Aura attachment choices or copying abilities.
- **701.42a–c.** The same post-exile, owner-controlled pair checks apply;
  mismatched halves and tokens still stay put. Either physical half may be
  the commander, not both. `evaluated` reports the combined commander;
  combat damage follows the designated card number. For hand/library the
  owner may divert just that half to command (903.9b–c). Graveyard/exile
  order precedes the fresh commander choice (903.9a). One departure now
  supplies both public successor IDs to M21 `blink` and `move` on `related`,
  including state-based deaths. A further zone change retires that ID.
  This does not track hidden successors, general multi-object instructions,
  Earthbend return on a meld, combined meld/mutate piles or arbitrary
  simultaneous replacements.
- **701.40b–d, 701.58b–d.** `face.turnUpPaid` accepts `route` just like
  `turnUp`: `printed` shows the physical creature types and explicit
  `front.manaCost` before payment; `morph` (default) and `disguise` show
  the projected face-up ability cost. For example, a fixed disguise cost
  of two life and a discard uses `{"kind":"turnUpPaid","route":"disguise",
  "object":10,"payment":[0,0,0,0,0,0],"discard":[3]}`. The shared M21
  payment order, mana sources, source-preservation and reversal rules apply.
  `turnUp` stays mana-only. No inferred printed price from `spell.cost`,
  X choice or linked frame payment is added.
- **701.40g, 701.58g.** A copied payable ability does not bypass the
  physical instant/sorcery reveal: after payment the card stays down and
  no face-up trigger fires. The existing entry profile (a), sequential
  library processing (e), player prohibition (f) and other 708 limits (h)
  are unchanged; no general face-down pile model is implied.

`src/judge_faces22.rs` verifies the executed transformed selector and
per-half command routing from supplied facts. Projection, copy construction,
cost execution, successor links and observer ordering are exercised through
the CLI in `tests/judge_faces22.rs`, not proved by those predicates.

### Designation transitions and destruction (v8)

`becameMonstrous`, `becameSuspected`, and `suspicionCleared` are trigger
signals for actual changes, not attempts. `regenerated` fires when destruction
is replaced by regeneration, not when a shield is created. `itself` matches
the affected permanent's object ID; `controlled` tests its evaluated
controller, not the controller of the instruction. `related` identifies
the affected permanent. Copies do not acquire the designations; leaving
the battlefield ends them without firing a suspicion-clearing trigger.
`monstrousX` uses the same source identity even after a blink. Independent
abilities can retain `lastMonstrousX` across adjudication receipts, including
delayed abilities whose source became monstrous after scheduling.

`exileInsteadOfDestruction` is a normalized static ability for replacing
that permanent's destruction by exile. It applies to explicit destruction
and lethal/deathtouch state-based actions, not sacrifices or zero toughness.
When multiple represented effects apply, the affected controller chooses
from the applicable subset of `["static","shield","exile"]`. The first
two regenerate, and only `shield` spends one temporary shield. Identical
temporary shields are interchangeable. Simultaneous state-based replacement
choices use APNAP order. Ordinary regeneration triggers see the resulting
battlefield; leaves/dies triggers use the pre-event battlefield. Damage
prevention pools are not destruction replacements. This is not an arbitrary
replacement-text interpreter. See `tests/judge_statuses22.rs`.

Regeneration and its tap share the resulting battlefield. An already
tapped permanent can regenerate again without another `becomesTapped`.
`tests/judge_events22.rs` covers both paths, competing exile, and a
departed detach observer using its last monstrous value to endure.

## Creation, discard and permanent event hooks (M22)

These descriptors extend the existing effect and player records. The
CLI cases are in `tests/judge_tokens22.rs`.

- **701.3d.** `becomesUnattached` observes the attachment on the old
  battlefield (603.10c), including reattachment, explicit detach, state
  checks, either object's departure and player departure. `itself` means
  the attachment; `related` is the *old* object ID, not its successor.
  A player host is recorded in `detached.host` and has no `related` ID.
  There is no host-specific trigger predicate. Repeating an attachment
  or failing to move it does not fire.
- **701.7b.** Player field `"doubleTokensOfType":"artifact"` doubles a
  matching creation batch once, using the instructed face (the oriented
  face for a populated double-faced token). Existing `entry` rules see
  prospective characteristics after layers. Use `batchChoices:true`
  when multiple tokens enter with entry rules. `tokenCreated` records
  each identity; single-ID action summaries name the first. This models
  one mandatory type-based doubler, not competing creation effects,
  arbitrary face substitution or an Oracle-text parser.
- **701.9b.** `{"type":"discard","subject":"controller","count":2}`
  uses the affected player's ordered picks. Add `"selection":{"player":1}`
  to let a live, in-range seat inspect the hand and choose, or
  `"selection":{"random":[1,0]}` for recorded zero-based indices into
  the shrinking hand in snapshot order. Supply exactly one index per
  actual discard, even for a singleton. The engine checks bounds and
  length, not randomness or fairness. After either selection the owner
  orders the cards top first (404.3 or 401.4). Inspection is not revelation.
- **701.9c.** Player field `"discardToLibrary":{"reveal":false}` sends
  discards to the top of that player's library, including cleanup and
  payments. Unless already publicly revealed, their characteristics are
  undefined for that discard: recruit and connive cannot count a nonland.
  `true` reveals before moving. Use `"special":[{"type":"discard",
  "kind":"artifact"}]` with a `specialObjects` hand ID for a typed cost.
  An undefined typed payment is illegal before the library move; the
  existing transaction reverses earlier reversible payments. The numeric
  `discard` cost requires no characteristics. Other hidden destinations,
  competing commander or Attraction routing and general reversal of
  earlier irreversible actions are outside this contract.
- **701.14a–d.** `fights` fires for each distinct participant after
  simultaneous noncombat damage and before state checks, even for zero
  damage. Missing, noncreature or illegal target slots do not fight.
  Self-fight doubles damage but gives one occurrence. `related` denotes
  the fighter, not its opponent; no combat declaration is made.
- **701.26a–b.** `becomesTapped` and `becomesUntapped` observe actual
  orientation changes, including payments, attacks, regeneration and
  the untap step. Entering tapped is not tapping. These are per-object
  signals, not a grouped “one or more” predicate. One-shot delayed
  orientation and detach triggers stop at `delayedEventBatch` rather
  than picking a first packet from a simultaneous event.

`src/judge_tokens22.rs` verifies the widened creation count and the
defined/undefined/illegal discard decision given the input flags.
Layer projection, visibility, choice replay, movement, trigger timing
and rollback remain integration-tested adapter behavior.
