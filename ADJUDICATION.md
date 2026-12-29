# v8 · Integrated Rust rulings

The rule baseline is **2026-11-06**. The adjudicator consumes explicit
typed game facts and programs, not English card text. It does not decide
whether the supplied Oracle data, shuffle outcomes or player identities
are authentic. No Lean installation or card database is required.

## Run a complete sequence

```sh
cargo build --locked --release
target/release/rust-mtg < examples/integrated-combat.json
```

The [example](examples/integrated-combat.json) starts at a main phase.
P0 plays a land, taps it to pay for a creature, and passes. P1 passes;
the creature resolves. Both pass through the beginning of combat. The
new creature has haste and attacks. P1 declares no blocks. The attacker
deals 3, and the surviving board advances to `postcombatMain`. The response
contains `committed: 19`, P1 on 17 life, no pending spells, and the same
physical creature card with a different current object ID.

The [second example](examples/entry-and-intervention.json) exercises a
different interaction. A 1/1 enters with two counters, creates a two-point
shield and schedules an end-step trigger conditional on having at least
19 life. The opponent responds with damage. With three damage, one gets
through and the trigger takes P0 from 19 to 21. With four damage, P0 is
at 18 and the condition fails on resolution. Both runs finish the same 13
commands. The integration test changes only that amount.

For a smaller request, send this JSON to standard input:

```json
{
  "version": 8,
  "operation": "adjudicate",
  "state": {
    "players": [{"life":20}, {"life":20}],
    "turn": 2, "active": 0, "priority": 0, "nextId": 2,
    "objects": [{
      "id":1, "card":1, "zone":"hand", "owner":0,
      "front":{"types":["land"],"manaLane":4}
    }]
  },
  "actions": [
    {"actor":0,"action":{"type":"playLand","object":1}},
    {"actor":0,"action":{"type":"mana","source":2}}
  ]
}
```

P0 ends with one green mana. Reusing object `1` after the move is illegal.
The model uses zero-based seats (2–8 players), W/U/B/R/G/C mana lanes,
top-first arrays, nonzero `u64` object IDs, `i64` life and `u64` amounts.
`card` identifies a physical card; `id` identifies this incarnation.
Private zones use the owner. The full state and event trace are **private
to the adjudicator**. A trusted host must use `view` to share information.

## Operations

| Operation | Contract |
| --- | --- |
| [`deck`](DECK.md) | Check declared name classes, limits, sideboard and Commander restrictions. |
| [`setup`](SETUP.md) | Replay deck order, mulligans and the start of a game using explicit input. |
| `adjudicate` | Apply a sequence to the supplied checkpoint. |
| [`characteristics`](DEFINITIONS.md) | Inspect the effective `face` of `object` in a trusted `state`. Not a viewer projection. |
| [`view`](VIEW.md) | Return an allowlisted viewer-specific projection, not raw state. |
| [`shortcut`](SHORTCUT.md) | Replay an exact voluntary cycle, accept, shorten or intervene. |
| [`growthShortcut`](GROWTH.md) | Guarded mana growth with a replayed interior checkpoint. |
| `forcedLoop` | Check the narrower mandatory recurrence below. |
| [`team`](TEAM.md) | Separate Two-Headed Giant resource adjudication. This is not ordinary seat scheduling. |
| [`range`](RANGE.md) | Influence on a frozen seat ring; not every effect is range-aware. |
| [`variant`](FORMATS.md) | Resolve Planechase and Archenemy command-deck decisions with explicit supplemental state. |

The ordinary `teams` variant uses individual turns and allied seats; it
is not a synonym for Two-Headed Giant. Read each operation's own response
contract before interpreting its status.

## Adjudication boundary

* The [model](src/protocol/game/model.rs), [action schema](src/protocol/game/action.rs)
  and [effect schema](src/protocol/game/program.rs) are the wire vocabulary.
  Deserialize an envelope with `state`, `actions` and optional `fuel`
  (default 4,096). Pass a returned `state` back without reconstructing IDs.
  Validation checks structural invariants, not reachability from setup.
* `check` settles an imported board and handles an imported untap step.
  Ordinary priority actions are `pass`, `playLand`, `mana`, `cast`,
  `activate` and [`face`](FACE-ACTIONS.md). `concede` is independent of
  priority. `attack`, `block`, `assign` and `cleanup` supply pending
  turn-based decisions; a pass cannot silently provide missing decisions.
* **`apply` and `move` are trusted resolver instructions**, not moves a
  player is authorized to submit. They model resolution and permit focused
  ruling probes. `apply` resolves a program without a physical source.
  Never forward an untrusted player's request directly to this process.
  See [library and token instructions](KEYWORDS.md), [counter and other
  actions](ACTIONS.md) and [random events](RANDOM.md).
  An explicit `unsupported` instruction names a missing rule, not an
  engine deduction. At execution an unknown rule ID is an invalid request;
  a known one returns `unsupported` with `declaredUnsupportedEffect`.
* A command stages a copy. On success, publish that state and its ordered
  events, then advance `committed`. Failure stops at that index. Previous
  commands remain committed. A preliminary state check before the first
  priority action can end the game without committing that action.
  Explicit `keepMana` on an illegal cast or activation is limited to
  independent tap sources actually used. It is replayed from the restored
  checkpoint, not from the failed proposal. An unmodeled reversal is
  `indeterminate`, not a purported legal undo.
* `choiceRequired` identifies the decision maker, options and rule. Replay
  the unfinished command from the reported checkpoint with its `choices`
  array extended by the zero-based selected index. Keep prior selections
  within that command. No implicit answer is selected when options differ.
  If a preliminary state check itself consumed choices before a later
  decision interrupted the command, the returned checkpoint precedes
  those choices so they can be replayed exactly once.
  The resolver has no network session, authorization or secret store.
* `applied` and `gameOver` are distinct from `illegal`, `invalidRequest`,
  `invalidState`, `unsupported`, `indeterminate`, `suspended` and
  `choiceRequired`. For ordinary adjudication the three rejection statuses
  `illegal`, `invalidRequest`, `invalidState` exit 1. Other statuses exit 0:
  **inspect `status`, not only the exit code**. Exhaustion rolls back the
  unfinished command; resume from the checkpoint with a higher budget.
  `remainingFuel` is an operational counter, not elapsed game time.

## Composing programs

* [Modes and permissions](MODES.md) add target groups at announcement.
  Targets are rechecked at resolution, not after each subsequent instruction.
* [Entry replacement](ENTRY.md) runs before entry counters and observers.
  [Shields](SHIELDS.md) participate in damage replacement choices.
* [Conditions and delayed triggers](TRIGGERS.md) enter the common APNAP
  queue. [Combat constraints](DEFENDERS.md) preserve the defending seat
  when a planeswalker departs.
* [Attachments and protection](ATTACHMENTS.md) use evaluated types, color,
  source identity and controller. [Other actions](ACTIONS-EXTENDED.md)
  include control and life exchange, clash, learn, recruit and heal.

## Recurrence

`forcedLoop` accepts `state`, optional `fuel` and an explicit list of
`declined` seats, not a caller's certificate. The current sufficient case
is an ordinary two-player priority checkpoint with a single non-spell,
non-targeted automatic life program, no replacements and no pending choice.
The engine settles the checkpoint, generates the two passes, observes a
resolution and a retrigger from the same source, and compares the complete
state. Only exact re-entry and both declines allow a draw. A missing
decline requests a decision. A player wishing to intervene supplies a
legal action via `adjudicate` at the proper priority window instead.
Nonclosure, optional effects and a fuel stop cannot justify a draw.
This intentionally does not solve general nontermination.

## Evidence and remaining work

`--cr-inventory ID` keeps historical v1–v7 `audit` separate from optional
v8 evidence. `--cr-inventory --v8` filters to the curated v8 mappings.
The [kernel ledger](VERIFICATION.md) describes what is actually proved.
The [open work list](TODO.md) tracks unported mechanics. Do not translate
the number of tests, mapped IDs or verifier checks into a CR percentage.
