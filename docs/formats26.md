# Draft and command-zone effects in v8

Use `operation:"adjudicate"` with one `state.formats26` branch. The whole
receipt, including `choices`, `options`, events, decks and `state`, is for
the **trusted judge only**. For a player send `operation:"view"` with
`version:8`, `viewer` and the returned `state`. Only distribute `view`.

## Conspiracy Draft

Pipe this to `rust-mtg` to finish a three-seat draft's last pack. All three
seats have two earlier picks. Seat 2 drafts first despite seat 0 being the
future starting player; the first choice selects a card and the second
notes a color. The remaining cards pass left.

```json
{
  "version":8,"operation":"adjudicate",
  "state":{"players":[{},{},{}],"turn":1,"active":0,"priority":0,"nextId":1,"objects":[],
    "formats26":{"draft":{"round":3,
      "piles":[
        [{"id":1,"front":{"name":"A","types":["land"]}},{"id":2,"front":{"name":"B","types":["land"]}}],
        [{"id":3,"front":{"name":"C","types":["land"]}},{"id":4,"front":{"name":"D","types":["land"]}}],
        [{"id":5,"front":{"name":"E","types":["land"]}},{"id":6,"front":{"name":"F","types":["land"]}}]],
      "rounds":[[
        [{"id":7,"front":{"name":"G","types":["land"]}},{"id":8,"front":{"name":"H","types":["land"]}}],
        [{"id":9,"front":{"name":"I","types":["land"]}},{"id":10,"front":{"name":"J","types":["land"]}}],
        [{"id":11,"front":{"name":"K","types":["land"]},"draft":"noteColor"},{"id":12,"front":{"name":"L","types":["land"]}}]
      ]]}}},
  "actions":[{"actor":2,"action":{"type":"draftPick"},"choices":[0,4]},
             {"actor":0,"action":{"type":"draftPick"},"choices":[1]},
             {"actor":1,"action":{"type":"draftPick"},"choices":[0]}]
}
```

Start with `round:1`, three rounds of equal-sized packs per round, one
pack and one empty pile per seat (3–8). Use globally unique nonzero physical
IDs. Submit one `draftPick` per seat per pass in agreed or externally
randomized order (905.2a); no priority, game actions or APNAP in draft.
Choices are zero-based; singleton picks consume none. `choiceRequired`
replays the entire command. Only the current pack, own pile, public
`faceUp` picks until draft completion and public `noteColor` (WUBRG) or
`notePick` (one-based overall pick) records are visible. Packs pass left,
right, left (increasing, decreasing, increasing seat; 905.1–2).

At round 4 the starting seat submits `{"type":"construct","decks":[...]}`
in seat order. Each entry has `main` (distinct owned pick IDs), optional
`basics` (five WUBRG basic land counts appended in that order), `shuffle`
(permutation of zero-based deck positions), `mulligans` (as in `setup`,
`[]` keeps) and optional `command` in chosen timestamp order. Leftovers
form that seat's sideboard. The shared Limited setup checks 40 cards,
deals seven, sets life to 20 and proceeds to first upkeep (905.3–6).

Example conspiracy pick: `{"id":31,"front":{"name":"Pact"},"agenda":1,
"conspiracy":{"continuous":[{"selector":{"type":"creature"},"yours":true,
"chosen":true,"changes":[{"adjust":{"power":1,"toughness":1}}]}]}}`.
No ordinary types; never in main. Designate via `command:[{"card":31,
"names":["Scout"]}]` before shuffling. `agenda` is 0 (public), 1 or 2;
provide exactly that many distinct canonical names. Only the owner sees
hidden details. At priority `{"type":"revealAgenda","source":N}` uses the
owner view's source, reveals names and starts the effect without a stack
frame (315, 702.106). Departure and game end disclose hidden agendas.

## Planechase and Archenemy

Use ordinary individual turns for Planechase and Conspiracy Draft. For
multiplayer Archenemy, supply `variant:"teams"`, `teams26:{}` and two
contiguous teams: the archenemy alone, and all heroes together. Start
after setup with the archenemy taking turn one. Two-player scheme
checkpoints also work without `teams26`. The shared turn and command
zone use the same priority, pending triggers and rollback checkpoint.
See [teams26](teams26.md) and `tests/judge_bridge26.rs`.

`formats26.supplement` contains `format` from [multiplayer](multiplayer.md)
after planar opening or at a scheme checkpoint, `active` entries
`{card,source,timestamp}` for every exposed card (physical format ID,
unique game identity below `nextId`, positive timestamp), and `scripts`
entries `{card,text?,event?}`. Never supply external trigger flags.
`text` here and `conspiracy` above support ordinary `triggers` and
`continuous` arrays. Each static effect has a v8 `selector`, optional
`yours` / `chosen` (agenda only), and `changes` for colors, keyword
grant/removal, ability loss, P/T setting, adjustment or switching. They
participate in ordinary layers and SBAs only while face up (611.3, 613.7).

`event` is a v8 effects array for chaos, encounter or motion respectively.
Missing chaos/encounter text stops as `unsupported`; absent scheme event
means no motion trigger. `{"type":"planarRoll","result":"planeswalker"}`
uses the ordinary priority window and `variant` payment rules; other
observed faces are `chaos` and `blank`. The sourceless walk (source 0),
encounter and scheme triggers use ordinary waiting, APNAP, passes and
countering. Archenemy precombat main automatically sets the top scheme in
motion. CR 704.6e–f consults actual pending and stacked sources. Multiple
returning schemes use owner choices nearest-top first.

In authorized effect programs use `{"type":"formats26","instruction":
{"kind":"motion"}}` (top scheme), `walk`, `abandon` with `card`, or
`untilWalk` with `selector`, `power` and `toughness`. The latter locks
current identities on resolution and expires at the next walk (611.2c,
901.11). See `tests/judge_formats26.rs` and `tests/formats26/` for replays.

## Proof and limits

`src/judge_formats26.rs` proves ordered pick removal, all-seat pack
rotation and the any-scheme / same-phenomenon pending-source predicates.
Rust assembles those inputs and handles serialization, visibility,
history, choices, timing and effects. Trust physical product, canonical
names, supplied text, preexisting snapshots, die results, shuffle and
dispute order; there is no card database or randomness authentication.
No arbitrary draft actions, note-dependent game text, special pregame
overrides, outside-card retrieval from these sideboards, activated command
abilities, multiple face-up planes, separate-deck departure processing,
range, `seats26`, Giant or other mixed turn profiles. The existing `variant` callback operation
remains separate. This is not a proof of the full variant or its privacy.
