# Voluntary shortcuts

For nested bodies or an intervention *inside* a decision queue use
[`loop25` in `adjudicate`](loop25.md). The older top-level operations
below retain their own admission rules.

Choose the operation by what changes after **one** round.

| After one round | Operation | What a successful check allows |
| --- | --- | --- |
| Identical serialized game | [`shortcut`](#exact-cycles) | Repeat an agreed cycle or stop before an agreed command. |
| One fixed mana credit in the supported position | [`growthShortcut`](#mana-growth) | Advance the reserve and replay the requested prefix. |
| A mandatory trigger repeats | [`forcedLoop`](README.md#recurrence) | Check the separate, narrow draw conditions. |

Neither voluntary operation establishes a draw. On intervention, retry the
**original proposal**, not the intermediate game as a new starting position.

[Back to v8 operations](README.md#operations)

## Exact cycles

`shortcut` takes the same trusted, complete `Game` and player commands as
`adjudicate`. This example proposes one million activations of an artifact
that taps to untap itself. Seat 1 accepts:

```json
{
  "version": 8,
  "operation": "shortcut",
  "state": {
    "players": [{"life": 20}, {"life": 20}],
    "active": 0, "priority": 0, "turn": 2, "nextId": 3,
    "objects": [
      {"id": 1, "card": 1, "owner": 0, "controller": 0, "zone": "battlefield",
       "front": {"types": ["artifact"], "abilities": [
         {"cost": {"tap": true}, "effects": [{"type": "untap", "subject": "source"}]}
       ]}},
      {"id": 2, "card": 2, "owner": 1, "controller": 1, "zone": "battlefield",
       "front": {"types": ["land"], "manaLane": 3}}
    ]
  },
  "proposal": {
    "proposer": 0, "rounds": 1000000,
    "actions": [
      {"actor": 0, "action": {"type": "activate", "source": 1, "ability": 0, "proposal": {}}},
      {"actor": 0, "action": {"type": "pass"}},
      {"actor": 1, "action": {"type": "pass"}}
    ]
  },
  "responses": [{"type": "accept", "actor": 1}]
}
```

The full request returns `applied` with reason `accepted`. To stop before
seat 1 passes in round six, replace `responses` and add `intervention` at
the top level:

```json
{
  "responses": [{"type": "shorten", "actor": 1, "round": 5, "actionIndex": 2}],
  "intervention": {"actor": 1, "action": {"type": "mana", "source": 2}}
}
```

With just the new `responses`, the result is `choiceRequired` with reason
`interventionRequired`. With both fields, the result is `applied` with reason
`intervened`. In both cases `completedRounds` is 5 and `actionIndex` is 2.

### Negotiation and results

* CR 733.2a: the proposer has priority in a stable game. Submit 1–1024 fixed
  commands and a positive `u64` round count. `fuel` defaults to 4096 and
  covers initial stabilization, one real cycle, and any intervention. It
  measures validation work, not skipped repetitions.
* CR 733.2b: every other live seat responds once in turn order after the
  proposer. A missing response returns `choiceRequired` with the next actor.
  A shortening names **completed** rounds and a zero-based command index.
  The seat must own that command. Each new endpoint must be strictly earlier
  than the previous one, comparing round first, then index.
* CR 733.2c: acceptance returns `applied` / `accepted`. Shortening without
  an intervention returns `choiceRequired` / `interventionRequired` with
  the actual checkpoint and actor. Resubmit the **original** request with
  the intervention, not the checkpoint as initial state. There are no
  client-supplied permits. The responder must replace a pass with a legal
  play or a play with a pass. Two different non-pass plays are not certified.
  Success returns `intervened` and the resulting game (`applied` or
  `gameOver`). A single `shortcut` event summarizes the skipped actions;
  the intervening command emits its ordinary events after it.
* Failed replay or intervention publishes no speculative events and retains
  the original state. For a missing in-command choice, supply `choices` on
  that command and retry. Exhaustion returns `suspended`. Illegal endpoints,
  wrong responders, and unchanged interventions return `illegal` with a
  rule and reason. Unknown request fields, including purported certificates
  and mandatory-loop flags, are not part of the input schema.

### Proof and limits

The adapter invokes `execute_action` for every edge and saves the selected
pre-command state during that replay. Each successful command has consumed
its entire choice queue. Missing or excess answers cannot cross a boundary.
The witness compares **all** serialized `Game` bytes, including ordered
zones, stack, waiting frames, pass history, cursors, timestamps and effects.
No projection, digest, or caller's assertion establishes equality.

`src/judge_loop.rs` uses the verified byte comparator and proves by induction
that for a fixed deterministic indexed transition whose successful round
has the observed endpoint, the same prefix after any authorized count of
closed rounds yields the original prefix state. Rust supplies that one-round
execution, serialization, and the mapping of commands and choices to the
indexed transition. The theorem does not verify Serde or the entire adapter.

Multiple seats may make priority plays. Only the proposer may own
in-command choices during the flat witness. Use `loop25` for decisions
by another seat. Supported plays are `activate`, `mana`, `cast`, `play`
and `playLand`. Administrative operations,
turn-based commands, retained-mana requests, fragmented loops (733.3),
conditional or nested shortcuts, and non-priority endpoints are outside
this profile. A legal replay that changes even one byte is `indeterminate`
(`noExactClosure`), not an additive extrapolation. An exact pass-only cycle
is also `indeterminate` (`mandatoryLoopUnproven`): neither repetition nor
timeout proves absence of optional decisions under 104.4b and 733.4–733.6.

Even a byte-identical replay is rejected as `unpredictableShortcut` if it
used a recorded coin flip, die roll, shuffle, private look, reveal or search
(including a declined search outside the game). One favorable random result
is not a certificate for future rounds. See the [separate forcedLoop
operation](README.md#recurrence) for the restricted mandatory case.
This operation never infers a mandatory draw. The v5 profile is separate.

## Mana growth

`growthShortcut` takes the same `state`, `proposal`, `responses`, optional
`intervention` and `fuel` shape as [shortcut](#exact-cycles). Unlike an exact
cycle, this cycle changes one mana lane per completed round. It is voluntary
and never establishes a draw.

The active player has priority in precombat main. The ordinary two-player
position has an artifact with one tap ability and optionally plain lands
with `manaLane`. The only nondefault player data are life and the six mana
lanes; the battlefield starts untapped, with no other effects or triggers.
Use this ability on the artifact:

```json
{"cost":{"tap":true},"targetKind":"permanent","minTargets":1,"maxTargets":1,
 "effects":[{"type":"mana","subject":"controller","lane":3,"amount":2},
            {"type":"untap","subject":{"target":0}}]}
```

Activate targeting the source itself (`proposal: {"targets":[{"object":1}]}`
for source 1). Proposer passes, then opponent passes: the targeted ability
resolves and the active player regains priority. Requiring a target matters:
a targetless, nonloyalty tap ability that simply adds mana and untaps itself
would instead resolve immediately under 605.1a and 605.3b. This profile
does not give an opponent a response window for that ability.

### Stop before the next credit

Under 733.2a–c the other player must explicitly accept, or shorten to
`{"type":"shorten","actor":1,"round":3,"actionIndex":2}` (seat 1 example).
This requests three completed cycles, then stops before seat 1's pass:
the artifact is tapped, its ability is on the stack and the fourth mana
credit has **not** been added. Without an intervention the result is a
`choiceRequired` checkpoint. Retry the original request with a legal
`mana` action by the responder to intervene. A pass is not a changed choice;
other intervention kinds are explicitly outside this profile.

### Admission and arithmetic limits

The adapter admits only the fixed commands, default payment and a sole
fixed positive credit in a single lane, followed by untapping the target.
It compares the entire admitted board to a constructed position so no
alternate face, replacement, copy, trigger, pending resolution, choice or
other nondefault mechanic can enter the accelerated path. A missing guard
returns `indeterminate`; malformed input and illegal native actions have
their ordinary rejection statuses.

For a nonzero completed count, `execute_action` witnesses all three edges.
The checked endpoint must equal the entire expected serialized `Game`
including the one-round credit; this is **not** an exact-cycle certificate
for the original state. The adapter then advances only the reserve and
executes any requested prefix at the resulting reserve, preserving frame
targets, last-known information and priority. A zero-round shortening
executes the prefix only. `judge_growth` specifies the reserve recurrence,
its exact finite result or overflow, and permitted checkpoint indices.
Correspondence between Rust admission/replay and this arithmetic is an
adapter obligation, not a proof of the entire native engine.

`fuel` bounds native work (stabilization, witness, prefix, intervention),
not the proposed count. Only credits at the agreed endpoint need fit a
`u64`; an overflow or exhaustion returns `suspended` with the original
board and no speculative events. See `tests/judge_growth.rs` for CLI
comparisons against unaccelerated adjudication.
