# v8 adjudication

Use `adjudicate` to apply commands to a trusted game snapshot under the
2026-11-06 rules. For other requests, see [Operations](#operations).
The host supplies card facts, shuffle outcomes and player identities. It must
keep the full response private and send players only a [view](setup.md#player-views).
Run commands from the repository root. No Lean installation or card database
is required.

## Play a land and use it

Send this complete request to `target/release/rust-mtg` on stdin after
`cargo build --locked --release`. Player 0 plays the land in hand, then taps it
for green mana. Notice that the second command uses `source: 2`.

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

The `moved` event records `card: 1`, `oldId: 1` and `newId: 2`. The physical
card stays the same, but the battlefield object has a new identity. Change
only `source` in the second command to see where execution stops.

| Second command | Exit | `status` | `committed` | Result |
| --- | ---: | --- | ---: | --- |
| `"source":2` | 0 | `applied` | 2 | `state.players[0].mana` is `[0,0,0,0,1,0]`. |
| `"source":1` | 1 | `illegal` | 1 | `reason: "notControlled"`. The land is still on the battlefield as object 2. |

## Read the result and resume

Check `status` first. These exit codes apply to `adjudicate`, not every v8 operation.

| Status | Exit | What to do |
| --- | ---: | --- |
| `applied` | 0 | Use the returned `state` for the next request. Keep the assigned IDs. |
| `gameOver` | 0 | Inspect the outcome. A preliminary state check can end the game before the next action. |
| `choiceRequired` | 0 | Ask the indicated decision maker and replay the unfinished command as described below. |
| `suspended` | 0 | If the budget ran out, resume from the checkpoint with more `fuel`. |
| `unsupported`, `indeterminate` | 0 | Inspect the rule and reason. Neither status proves the play illegal. |
| `illegal` | 1 | Correct the rejected action. Earlier committed commands still stand. |
| `invalidRequest`, `invalidState` | 1 | Correct the request shape or the supplied snapshot. |

Each command runs on a copy. Success publishes its state and events and
increments `committed`. When a response includes a resumable checkpoint, start
with `actions[committed]` rather than repeating the original list. If decoding
failed before dispatch, correct the input instead. Fuel measures work, not game time.

### Replay a choice

1. Keep the checkpoint and the uncommitted suffix of `actions`.
2. Append the selected option's zero-based index to the unfinished command's
   `choices`. Preserve all prior answers for that command.
3. Resubmit the suffix with that checkpoint. If a preliminary state check
   consumed choices, the checkpoint precedes them so they replay exactly once.

The CLI stores no session and does not choose between distinct options.
[Shortcuts](shortcuts.md) use a different retry contract.

### Reversing an illegal payment

An illegal cast or activation may explicitly request `keepMana` for independent
tap sources it actually used. The engine replays those sources from the
restored checkpoint, never from the failed proposal. A completed mill cost
can survive reversal even though the command did not commit. Read the
returned state and events before retrying; see [payment order and reversal](decisions.md#paying-selected-costs-and-reversing-an-illegal-play)
for the exception and the limits on `indeterminate` results.

If `state.pendingCommanders` is present, the completed mill and retained
mana are already in the returned checkpoint. Do **not** pay again. Submit a
`check` command on this state with the corrected 903.9a choice indices
(`0` to stay, `1` for the command zone). The command that failed to pay
is still uncommitted.

## Operations

| Operation | Contract |
| --- | --- |
| [`deck`](setup.md#deck-construction) | Check declared name classes, limits, sideboard and Commander restrictions. |
| [`setup`](setup.md#game-setup) | Replay deck order, mulligans and the start of a game using explicit input. |
| `adjudicate` | Apply a sequence to the supplied checkpoint. |
| [`characteristics`](objects.md#characteristic-definitions) | Inspect the effective `face` of `object` in a trusted `state`. Not a viewer projection. |
| [`view`](setup.md#player-views) | Return an allowlisted viewer-specific projection, not raw state. |
| [`shortcut`](shortcuts.md#exact-cycles) | Replay an exact voluntary cycle, accept, shorten or intervene. |
| [`adjudicate` with `loop25`](loop25.md) | Replay a nested proposal, change a decision, or check a mandatory period and responses. |
| [`growthShortcut`](shortcuts.md#mana-growth) | Guarded mana growth with a replayed interior checkpoint. |
| `forcedLoop` | Check the narrower mandatory recurrence below. |
| [`team`](multiplayer.md#two-headed-giant) | Separate Two-Headed Giant resource adjudication. This is not ordinary seat scheduling. |
| [`range`](multiplayer.md#limited-range-of-influence) | Influence on a frozen seat ring; not every effect is range-aware. |
| [`variant`](multiplayer.md#planechase-and-archenemy) | Resolve Planechase and Archenemy command-deck decisions with explicit supplemental state. |
| [`adjudicate` with `seats26`](seats26.md) | Unequal influence, Emperor or concurrent Grand Melee turn markers. |
| [`adjudicate` with `teams26`](teams26.md) | Shared turns, team priority, personal costs and joint combat decisions. |
| [`adjudicate` with `formats26`](formats26.md) | Continuous command effects, scheme triggers, or Conspiracy Draft picks and notes. |

The ordinary `teams` variant uses individual turns and allied seats; it
is not a synonym for Two-Headed Giant. Read each operation's own response
contract before interpreting its status.

## Adjudication boundary

Supply `state`, `actions` and optional `fuel` (default 4,096). `remainingFuel`
counts work left. Validation checks structure, not reachability from setup.
The [model](../src/protocol/game/model.rs), [actions](../src/protocol/game/action.rs)
and [effects](../src/protocol/game/program.rs) define the JSON fields.

- Seats are zero-based (2–8 by default; up to 32 with `seats26` or
  `teams26`, subject to the profile). Mana lanes are W/U/B/R/G/C. Ordered
  zones are top first and private zones use the owner. Object IDs are
  nonzero `u64` values. Life is `i64` and amounts are `u64`.
- `check` settles an imported board, including an imported untap step.
  `pass`, `playLand`, `mana`, `cast`, `activate` and [`face`](objects.md#morph-actions)
  require priority. `concede` does not.
- `attack`, `block`, `assign` and `cleanup` answer turn-based decisions.
  Passing cannot supply a missing decision.
- **Never forward untrusted player input to `apply` or `move`.** These are
  resolver instructions. `apply` runs a program without a physical source.
  An explicit `unsupported` instruction names a missing rule: an unknown ID
  is invalid, while a known ID returns `unsupported` with `declaredUnsupportedEffect`.

## Composing programs

* [Modes and permissions](decisions.md#modes-targets-and-permissions) add target groups at announcement.
  Targets are rechecked at resolution, not after each subsequent instruction.
  [Keyword abilities](abilities.md) cover player shroud, hexproof from a
  quality and interactions with other target restrictions.
* [Entry replacement](events.md#battlefield-entry) runs before entry counters and observers.
  [Shields](events.md#damage-prevention) participate in damage replacement choices.
* [Conditions and delayed triggers](events.md#delayed-triggers-and-intervening-conditions) enter the common APNAP
  queue. [Combat constraints](decisions.md#combat-declarations) preserve the defending seat
  when a planeswalker departs.
* [Attachments and protection](objects.md#attachments-protection-and-transformation) use evaluated types, color,
  source identity and controller. [Other actions](actions.md#additional-actions)
  include control and life exchange, clash, learn, recruit and heal.

For [library and token effects](actions.md#library-and-token-effects),
[counter actions](actions.md#keyword-actions) and [recorded random events](actions.md#flips-and-rolls),
choose the instruction family before supplying the command's choices.

## Run a complete sequence

```sh
cargo build --locked --release
target/release/rust-mtg < examples/integrated-combat.json
```

The [example](../examples/integrated-combat.json) starts at a main phase.
P0 plays a land, taps it to pay for a creature, and passes. P1 passes;
the creature resolves. Both pass through the beginning of combat. The
new creature has haste and attacks. P1 declares no blocks. The attacker
deals 3, and the surviving board advances to `postcombatMain`. The response
contains `committed: 19`, P1 on 17 life, no pending spells, and the same
physical creature card with a different current object ID.

To see how the same 13 commands can yield different life totals, follow the
[entry and intervention example](events.md). Change only the damage amount
and compare the delayed trigger's condition before and after the response.

## Recurrence

`forcedLoop` accepts `state`, optional `fuel` and an explicit list of
`declined` seats, not a caller's certificate. Start at an ordinary
unlimited-range priority checkpoint with at least two live players, one
untargeted mandatory life trigger, no replacements and no pending choice.
Each generation passes priority around the live seats, resolves one frame
and requires one replacement trigger. The engine checks up to 64 generations.
Only exact re-entry and declines by every live seat allow a draw. A missing
decline requests a decision. Use [loop25](loop25.md) in `adjudicate`
to intervene at a specific generation.
Nonclosure, optional effects and a fuel stop cannot justify a draw.
This intentionally does not solve general nontermination.

## Evidence and remaining work

Use [the inventory](../rules/README.md#inspect-an-entry) to trace a rule ID,
[the contract map](verification.md#contract-map) to check the proof scope,
and [the roadmap](../TODO.md#coverage-baseline) to find planned work.
