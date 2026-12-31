# Replaying nested shortcuts and mandatory periods

This v8 `adjudicate` request repeats an inner cycle a million times and the
outer sequence twice. Seat 1 stops before its pass in the final inner cycle
of the second round and taps its land instead. The artifact is still tapped,
its untap ability is still on the stack, and seat 1 has one mana in lane 3.
Pipe the JSON to `cargo run --locked --offline --quiet`.

```json
{
  "version": 8, "operation": "adjudicate",
  "state": {
    "players": [{"life":20},{"life":20}], "turn":2, "active":0, "priority":0, "nextId":3,
    "objects": [
      {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
       "front":{"types":["artifact"],"abilities":[{"cost":{"tap":true},
                "effects":[{"type":"untap","subject":"source"}]}]}},
      {"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
       "front":{"types":["land"],"manaLane":3}}
    ]
  },
  "actions": [{"actor":0,"action":{"type":"loop25","instruction":{
    "type":"exact","rounds":2,
    "body":[{"times":1000000,"body":[
      {"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{}}},
      {"actor":0,"action":{"type":"pass"}},
      {"actor":1,"action":{"type":"pass"}}
    ]}],
    "responses":[{"type":"shorten","actor":1,"round":1,"index":2999999}],
    "intervention":{"actor":1,"action":{"type":"mana","source":2}}
  }}}]
}
```

**Finite proposals (733.2a–c).** Each node is a fixed ordinary priority
command (including its choice queue) or a positive repeat of a nonempty
body. The proposer has priority. Multiple seats may act. Allowed commands
are `pass`, `activate`, `cast`, `play`, `mana` and `playLand` without
retained-mana requests. A closed pass-only period is `indeterminate`
even if a resolution consumed an answer. Each repeat and the
outer round must close on the *entire* serialized game. Recorded random
outcomes are not repeatable evidence. The native witness also refuses
irreversible transactions and private looks, searches and reveals, even
if the serialized board recurs. This includes `searchOutside` before an
answer or after a decline. The witness never returns private search options.
A successful intervention is executed and settled once. Its commander
choices belong to the intervening command, not the wrapper. Extra wrapper
answers are rejected. An unsuccessful intervention cannot publish a
partial irreversible payment.
CR 702 cast and counter trigger payloads and turn histories participate in
the same full-board comparison. `round` counts completed outer rounds;
`index` counts primitive commands in the expanded round, starting at zero.
No expanded list is allocated. An unrepresentable inner width suspends.

Each other live seat responds once in turn order, accepting (`type: accept`
and `actor`) or shortening to a strictly earlier point. At a command boundary
the responder must own that command; supply a legal change from pass to play
or vice versa. At a decision **inside** a command add `choice` (zero-based
among consumed choices). The native receipt, not the command actor, determines
who can change it. Supply `answers`, starting with a different answer at
that position, followed by any choices needed for the new branch. The
prefix of answers is replayed unchanged. An omitted answer returns the
engine's choice prompt. Retry the original command, not an invented mid-stack
snapshot. Unfinished or rejected commands commit no part of the proposal;
preceding `adjudicate` commands and pre-priority stabilization retain their
ordinary semantics.

The existing top-level `shortcut` also admits multiple priority drivers; use
`loop25` for nested repeats or another player's interior choices. Neither
finite, agreed proposal establishes a draw or determines who must break an
unagreed fragmented loop under 733.3.

**Mandatory periods (733.4–5, 104.4b).** On a stable, unlimited-range
ordinary board with one pending mandatory life-change trigger, use
`{"type":"mandatory","declined":[0,1]}` as the instruction (example for
two live seats). The engine derives all passes, resolves the frame, checks
that exactly one trigger replaces it and checks full closure. It can follow
up to 64 successive single-frame generations, including different programs
and different life totals. Every consumed program must consist solely of
unconditional positive controller life gains/losses; no replacements,
random outcomes or in-loop choices qualify. A missing live seat is asked
in active-player-first order. It may submit an `intervention` priority play
instead of declining, optionally naming its zero-based generation `window`
within the witnessed period. No one must use an unrelated card to stop a
loop. Only closure plus all declines commits `mandatoryDraw`; fuel exhaustion
or a missing witness never does. The top-level `forcedLoop` shares this
analysis. This is not a general mandatory-loop search, an “unless” resolver
(733.6), or a limited-influence partial draw (104.4f).

**Proof boundary.** `src/judge_loop25.rs` checks the flattened position
against the mathematical width × count without multiplying machine integers.
Given an observed deterministic native round, it proves the selected residue
has exactly the prefix state after the corresponding complete repetitions.
The choice kernel checks the responder against the observed chooser, preserves
every earlier answer, and requires the replacement suffix to start differently
or stop for a choice. The draw kernel compares full bytes and checks live-seat
coverage. Every seat preceding a returned responder in the supplied order
must have declined. The proof of unbounded recurrence is conditional on
the observed transition. Rust supplies
the tree traversal, canonical serialization, frame and event provenance,
seat list and dispatch to ordinary `execute_action`, including choices and
SBAs. Those adapters, input authenticity, player decisions and the full CR
are not verified by those theorems. Work fuel covers real witnesses and
interventions, not skipped iterations. Non-identical nested states, arbitrary
growth, conditional shortcuts and tournament policy are outside this contract.

`cargo test --locked --offline --test judge_loop25` compares full boards
against explicit command replay across seat counts, drivers, nested lengths,
interior choices, SBA departures and mandatory intervention windows.
