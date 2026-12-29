# Native exact-cycle shortcuts (v8)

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

To interrupt before seat 1 passes in the sixth round, replace `responses`
and add `intervention` at the top level:

```json
{
  "responses": [{"type": "shorten", "actor": 1, "round": 5, "actionIndex": 2}],
  "intervention": {"actor": 1, "action": {"type": "mana", "source": 2}}
}
```

## Negotiation and results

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
  client-supplied permits. The responder must make a legal non-pass priority
  play. Success returns `intervened` and the resulting game (`applied` or
  `gameOver`). A single `shortcut` event summarizes the skipped actions;
  the intervening command emits its ordinary events after it.
* Failed replay or intervention publishes no speculative events and retains
  the original state. For a missing in-command choice, supply `choices` on
  that command and retry. Exhaustion returns `suspended`. Illegal endpoints,
  wrong responders, and unchanged interventions return `illegal` with a
  rule and reason. Unknown request fields, including purported certificates
  and mandatory-loop flags, are not part of the input schema.

## Proof and limits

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

Only one driver is supported: the proposer makes at least one non-pass play;
others pass and make no additional decisions. Supported priority plays are
`activate`, `mana`, `cast`, and `playLand`. Administrative operations,
turn-based commands, retained-mana requests, fragmented loops (733.3),
conditional or nested shortcuts, and non-priority endpoints are outside
this profile. A legal replay that changes even one byte is `indeterminate`
(`noExactClosure`), not an additive extrapolation. An exact pass-only cycle
is also `indeterminate` (`mandatoryLoopUnproven`): neither repetition nor
timeout proves absence of optional decisions under 104.4b and 733.4–733.6.

Even a byte-identical replay is rejected as `unpredictableShortcut` if it
used a recorded coin flip, die roll or shuffle. One favorable random result
is not a certificate for future rounds. See the [separate forcedLoop
operation](ADJUDICATION.md#recurrence) for the restricted mandatory case.
This operation never infers a mandatory draw. The v5 profile is separate.
