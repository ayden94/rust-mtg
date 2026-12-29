# Two-Headed Giant resource checkpoints (v8)

`team` accepts a trusted, public-to-the-judge snapshot, **not** an ordinary
`adjudicate` game with `variant: "teams"`. Those games track individual
life, poison and departures. This operation has exactly two shared pools,
each with two adjacent seats (CR 810.1–5). Only the team can leave or win.

```json
{
  "version": 8,
  "operation": "team",
  "state": {},
  "actions": [
    {"actor": 1, "action": {"type": "payLife", "amounts": [3, 2]}},
    {"actor": 3, "action": {"type": "apply", "effects": [
      {"type": "change", "subject": {"player": 0}, "kind": "damage", "amount": 5},
      {"type": "change", "subject": {"player": 1}, "kind": "loseLife", "amount": 4}
    ]}}
  ]
}
```

This leaves team 0 at 16 and team 1 at 30. Both heads on team 0
were affected, but neither has a personal copy of the life total.

## Snapshot

`state: {}` initializes the default opening resources, after keeping seven
cards each without a mulligan (103.5, 103.4a). All fields are optional.

- `startingTeam`: 0 (default) or 1. The response's `skipFirstDrawTeam`
  records which team skips its first draw step (805.3, 810.6); it does
  not advance a turn.
- `teams`: exactly two objects. Each has `life` (signed 64-bit, default 30),
  `poison` (unsigned 64-bit, default 0), and `members` (two objects).
  Team 0 contains seats 0 and 1; team 1 contains 2 and 3. The first seat
  in each pair represents the primary player (805.2). To query a player's
  life or poison use that team's entire total (810.9a, 810.10a,d).
- Each member has `handSize` (default 7) and `mana` (six unsigned counts
  in WUBRGC order, default all zero). These remain private resources in
  the rules sense, not information hidden in the judge response. Boolean
  fields default false: `failedDraw`, `cantWin`, `cantLose`, `cantGainLife`,
  `cantLoseLife`, `cantGetPoison`. A prohibition on either member affects
  both. `failedDraw` reports an attempted draw from an empty library since
  the prior check; it is consumed at the next check (704.5b).
- `outcome`: absent or null on input. Terminal responses contain `"draw"`
  or `{"winners":[0,1]}` / `{"winners":[2,3]}` and are not resumable.

## Commands

`actor` is a seat, not a team number. Each command is a checkpoint.
Use `check` for a pending state-based check on import. An empty action
list just normalizes the snapshot. Effect input represents instructions
already authorized for resolution; it is not a way to cast spells.

| `action.type` | Additional fields and meaning |
|---|---|
| `check` | Check both teams together for life ≤ 0, poison ≥ 15, or a failed draw (704.3, 704.6a–b, 810.8c–d). |
| `apply` | `effects` uses v8 `change` (`kind`: `gainLife`, `loseLife`, `damage`, `poison`; unsigned `amount`), `win` or `lose`. `subject` is `{"player":n}` or `"controller"` (actor). Resolve in order, then check once, not between packets (704.4). Direct game results are immediate. |
| `damage` | `player`, `amount`, optional `infect` and `lifelink` booleans. Actor controls the source. Input damage is after prevention; the recipient and life or counter consequences are separate (120.3a,b,f, 810.9–10). |
| `removePoison` | `player`, `amount`; remove up to the available shared counters (810.10b). |
| `payLife` | `amounts` is a pair in **member order** for actor's team. The combined payment must be legal; zero is always allowed (119.4a–b, 810.9b,h). |
| `setLife` | `player`, `life`; optional `both:true` means an effect setting both teammates' totals. Choose the single affected member with command-level `choices:[0]` or `[1]` (810.9c–d). |
| `exchangeLife` | `players:[a,b]`; teammate exchanges or blocked exchanges change neither total (701.12a,c, 810.9e). |
| `results` | `wins` and `losses` are arrays of seats for **simultaneous direct effects**, not pending state-based actions. Loss beats a simultaneous win. Both teams losing draws; a sole survivor wins even under a win prohibition (104.2a,c, 104.3f, 104.4d, 810.8a). Two competing unblocked direct wins return `unsupported`. |
| `concede` | Actor's whole team leaves immediately despite loss prohibitions (104.3a, 810.8b). |

At most 1,024 commands. `fuel` defaults to 4,096, charged per command,
effect and direct-result seat. A failed command rolls back state and events,
not spent fuel. `committed` counts completed commands. Resume from `state`
with the remaining suffix and supply missing choices or fuel. Overflow
returns `suspended`, never a wrapped total.

## Boundary

No team priority or turn simulation, combat declarations, individual
passes, stack, objects, deck operations, replacements, triggers, mulligans,
redistribution or larger teams (810.11). Unsupported instructions are
rejected, not interpreted as ordinary game steps. The adapter does not
validate where an effect came from or derive prohibitions from cards.
`src/judge_team.rs` specifies checked life changes, combined payment and
two-team state-based outcomes; JSON, packet interpretation, choice handling
and traces are outside that proof. `tests/judge_team.rs` exercises the
stdin boundary.
