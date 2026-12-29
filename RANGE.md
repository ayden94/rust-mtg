# Limited range of influence (v8, CR 801)

On a trusted multiplayer `Game` (3–8 original seats), set `range` to the
common seat radius, from 0 (self only) through 255. Omit it or use `null`
for ordinary unrestricted play. Count either way around the table, not
along priority passes. `rangeSeats` is the ring **at turn start** in
ascending seat order, with rotation allowed. Empty or omitted means all
original seats. For a later turn omit seats that left before that turn,
but keep everyone who left during it, including the active seat. A departed
player occupies a position, not a place on the list of live recipients.
Return the full `adjudicate` checkpoint on replay (801.2–2c).

`range` is also a read-only operation. For example, after seat 1 leaves,
seat 2 is not yet adjacent to seat 0:

```json
{
  "version": 8, "operation": "range",
  "state": {
    "players": [{"life":20},{"lost":true},{"life":20},{"life":20},{"life":20}],
    "active": 0, "priority": 0, "turn": 2, "nextId": 1, "objects": [],
    "range": 1, "rangeSeats": [0,1,2,3,4]
  },
  "question": {"kind":"affected","controller":0}
}
```

The result has `status:"applied"`, `rule:"801.10"` and `players:[0,4]`.
Lists use active-player-first turn order, skipping departed seats. The
operation neither advances the game nor resolves choices or spends fuel.
`allowed` tests **only range**, not timing, hexproof or other restrictions.

Entities are `{"player":0}`, `{"object":1}` or
`{"battle":{"object":1,"protector":4}}`. Use current IDs. Battlefield
control is evaluated; a controllerless card uses its owner (108.4a).
A distant battle needs the explicit protector fact or returns `unsupported`
(801.2d). This fact is local to the question, not stored on the permanent.

| Question `kind` | Other fields | Result |
| --- | --- | --- |
| `influence`, `choose` | `actor`, `subject` entity | `allowed` for that player (801.2, 801.5a) |
| `target` | `controller`, optional `chooser`, `subject` entity | `allowed` for both (801.4, 801.5a) |
| `mode` | `actor`, `reference` entity | `allowed` even if `referenceInRange` is false (801.5b) |
| `choosers` | `controller`, `eligible` distinct live seats | Local candidates or the closest eligible seat to the left (increasing seats, 801.5c) |
| `activate` | `actor`, `object` ID | `allowed` by 801.6 |
| `trigger` | `controller`, `participants` entities (1–4096) | `allowed` only for a wholly local event (801.7); supply the appropriate pre- or post-event snapshot |
| `prevent` | `controller`, `source` object ID, `recipient` entity, `specified`: `source`, `recipient`, `both` or `neither` | `allowed` for that prevention scope; both endpoints must be local when neither is specified (801.13b) |
| `affected`, `draw` | `controller` | Local seats including controller (801.10, 801.15) |
| `win` | `player` | In-range opponents subject to loss before prohibitions; requires limited range (801.14) |
| `mandatoryLoop` | `objects` IDs of controlled objects in a known mandatory loop | Union of controllers' neighborhoods (801.16) |
| `restart` | none | All live seats regardless of range (801.17) |

These are scope decisions, not permission to declare a loop, restart,
remove players, apply a replacement, or submit a private player view.
They do not certify recurrence or reconstruct missing last-known information.
In `adjudicate`, a direct win instruction with a limited radius instead
eliminates the affected opponents who can lose. It does not award a global
win while an out-of-range opponent survives. See `tests/judge_timing.rs`.
Ordinary `teams` uses individual seats, not shared turns or Two-Headed Giant.
No unequal radii, Emperor setup, Grand Melee markers or planar exceptions.
`src/judge_range.rs` verifies the shortest cyclic distance and inclusive
radius test. Snapshot history, ring validation, control evaluation and
question interpretation are outside that proof. See `tests/judge_range.rs`.
