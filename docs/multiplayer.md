# Multiplayer and variants

Choose the operation by the state you need to keep. `variant: "teams"`
inside an ordinary game is different from both `operation: "team"` and
`operation: "variant"`.

| Task | Operation | State to supply |
| --- | --- | --- |
| Play allied seats with individual turns and resources | [`adjudicate`](README.md) | Ordinary `Game` with `variant: "teams"` |
| Schedule [shared team turns](teams26.md) | `adjudicate` | `teams26` and the team seats |
| Use [unequal radii, Emperor or Grand Melee](seats26.md) | `adjudicate` | `seats26` and its turn-start ring or markers |
| Play [command effects or Conspiracy Draft](formats26.md) | `adjudicate` | `formats26`; send only `view` responses to drafters |
| Resolve [Two-Headed Giant](#two-headed-giant) resources | `team` | Two shared pools, no turn or stack simulation |
| Ask a [range question](#limited-range-of-influence) | `range` | Ordinary `Game` and its turn-start seat ring |
| Resolve [Planechase or Archenemy](#planechase-and-archenemy) procedures | `variant` | `state.game` and the supplemental `state.format` |

[Back to v8 operations](README.md#operations)

## Two-Headed Giant

Each team has two adjacent seats (CR 810.1–5). Only the team can leave or
win. Send this complete request to see how two members share one total:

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

### Snapshot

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

### Commands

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

### Boundary

No team priority or turn simulation, combat declarations, individual
passes, stack, objects, deck operations, replacements, triggers, mulligans,
redistribution or larger teams (810.11). Unsupported instructions are
rejected, not interpreted as ordinary game steps. The adapter does not
validate where an effect came from or derive prohibitions from cards.
`src/judge_team.rs` specifies checked life changes, combined payment and
two-team state-based outcomes; JSON, packet interpretation, choice handling
and traces are outside that proof. `tests/judge_team.rs` exercises the
stdin boundary.

## Limited range of influence

For ordinary CR 801 games (3–8 original seats), set `range` to the
common seat radius, from 0 (self only) through 255. Omit it or use `null`
for ordinary unrestricted play. Count either way around the table, not
along priority passes. `rangeSeats` is the ring **at turn start** in
ascending seat order, with rotation allowed. Empty or omitted means all
original seats. For a later turn omit seats that left before that turn,
but keep everyone who left during it, including the active seat. A departed
player occupies a position, not a place on the list of live recipients.
Return the full `adjudicate` checkpoint on replay (801.2–2c).

### Query the turn-start ring

The `range` operation is read-only. In this request, seat 1 has left. Its
place in the ring still separates seats 0 and 2 for the rest of this turn:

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
Ordinary `teams` defaults to individual turns. The opt-in [team](teams26.md)
and [seat profiles](seats26.md) have separate admission rules. Do not add a
common radius to an unequal-radius profile.
`src/judge_range.rs` verifies the shortest cyclic distance and inclusive
radius test. Snapshot history, ring validation, control evaluation and
question interpretation are outside that proof. See `tests/judge_range.rs`.

## Planechase and Archenemy

`operation: "variant"` accepts `{version:8, operation, state:{game,format}, actions, fuel?}`.
`game` is the **existing, validated v8 Game**. It supplies seats, turn, step,
priority, stack, pass history and mana, and comes back in `state.game`.
To roll during an established Planechase game, put this command in the
`actions` array. It is not a complete `variant` request:

```json
{"actor":0,"action":{"kind":"roll","result":"blank","payment":[0,0,0,0,0,0]}}
```

`result` is the observed physical die face, not a player choice or a random
number generated by the judge. The example requires the first special-action
roll of that turn and a legal priority window.

### State

Deck order is **top first**. Every card is `{id,name,cardType}`. IDs are
nonzero physical-card labels unique in the format snapshot, **not** Game
object IDs; a reference to a face-up object is not preserved when the card
turns face down. Supply the complete, already shuffled command-zone decks,
including exposed cards separately. Names are canonical English names,
not keys into an Oracle database.

* `format.kind:"planechase"`: `communal:false`, `decks:[...]` (one array per
  seat), or `communal:true` and exactly one array. `exposed` is null at
  opening, otherwise `{deck,card}`; `deck` is its original deck index.
  For more face-up cards, supply `additionalExposed:[{deck,card},...]`.
  The primary card and this list describe one simultaneous departure, not
  a sequence of walks. For cards going to the same bottom, supply the
  owner's selected relative order (nearest the top first).
  Types are `plane` or `phenomenon`. Name uniqueness, minimum size and
  phenomenon limits apply separately or communally (901.3, 901.15a–c).
  `rollTurn` and `rolls` default to zero. `walkTrigger` is null or its
  controller seat. The ordinary active seat is the planar controller.
* `format.kind:"archenemy"`: `archenemy` seat, `deck:[...]`, `exposed:[...]`
  (defaults empty), `lastEntry` (defaults zero). Cards are `scheme` or
  `ongoingScheme`; at least twenty, at most two per English name (904.3).
  `detached` optionally lists face-down cards already removed from the deck
  by a supplied effect; `faceUpInDeck` optionally lists IDs turned face up
  without moving off the deck. Do not also list these IDs in `exposed`.
  If the supplied Game represents teams, the designated seat must be alone
  against the other team. An ordinary Game is a projection of the
  archenemy's turn, not a simulation of the opponents' shared turns. For
  that procedure use [shared-team Archenemy](formats26.md).

### Procedures

Each command has an `actor`, `action` and optional `choices` (indices).

| `action.kind` | Boundary and result |
|---|---|
| `startingPlane` | After opening hands and opening actions, use the first turn's `untap` snapshot **before** untapping. The starting seat bottoms phenomena in order until it exposes a plane; none of those reveals triggers an ability (901.5). |
| `roll` | At actual priority, active seat and empty stack in either main phase. Pays generic mana equal to earlier special-action rolls this turn. `payment` gives exact WUBRGC lane amounts. Omit for zero cost, or for cost one to choose between funded lanes. |
| `effectRoll` | An already-authorized effect rolls the die; supply `result`, no payment. Does not increment the special-action count or give priority during resolution. Both roll kinds emit a symbolic roll; `chaos` emits a chaos event; `planeswalker` records a **sourceless** triggered ability controlled by the roller, not immediate travel (901.8–9d). |
| `resolveWalk` / `counterWalk` | The external stack has reached resolution / countering of that recorded trigger. Actor identifies its controller. Only the planar controller can actually planeswalk; countering does not change planes. |
| `effectWalk` | An already-authorized instruction to the planar controller. Bottom **all** exposed planes and phenomena in their originating decks, then turn up exactly one top card from the controller's deck or the communal deck (701.31a–d). `planeswalked.details.away` identifies all former cards and types; `to` and `toType` identify the destination. Only a newly turned-up phenomenon emits `encounter` (312.5). |
| `ownerLeft` | Separate-deck callback, with `game` immediately after ordinary departure and `format` immediately before its command-zone consequences. Remove all departed seats' decks and exposed cards; never bottom them. If any exposed card left, the surviving planar controller reveals a new top card without bottoming surviving exposed cards (901.10). A departing plane cancels a pending walk ability. Invoke before advancing other format procedures. |
| `checkPhenomenon` | At the would-get-priority check, actor is planar controller. Optional `card` selects the exposed phenomenon (defaults to the primary card). `sourceTriggerLive` specifies whether a trigger **of this phenomenon** is waiting or has not yet left the stack. Hold this source if true, otherwise planeswalk (704.6f). Check any other source separately before granting priority. |
| `beginPrecombatMain` | Event input: the archenemy's first main phase has **just begun**, not an arbitrary main-phase priority action. Once per turn, expose the top scheme before priority; the turn-based action itself does not use the stack (505.3, 904.9). |
| `setInMotion` | An already-authorized effect, with the archenemy as `actor`. `cards:[null,null]` sets two successive top schemes in motion. Each entry may instead be a supplied physical scheme ID. Each iteration reads the **current** top, removes the card only if it is that top, and turns it face up only if necessary. Even an already exposed scheme emits its own motion event. A null entry with an empty deck does nothing; an unknown explicit ID rejects the command. Charge one fuel per entry in addition to the command. No priority, cleanup, or new main-phase entry between entries (701.32a–c). |
| `checkSchemes` | At the would-get-priority check, `pending` and `stacked` describe triggered abilities of **any scheme**, not just the currently exposed one. Either blocks bottoming. Otherwise a nonongoing scheme returns to the bottom; ongoing schemes remain (704.6e, 904.10–11). |
| `abandon` | An authorized effect turns the indicated face-up ongoing `card` face down and returns it to its owner's bottom (701.33). It cannot abandon a regular scheme or a face-down ongoing scheme. |
| `resumeExternal` | Explicit acknowledgment of a command-zone handoff (below); not a pass, spell resolution, or automatic execution of card text. |

### Resume after a format event

Opening, rolling, travel, setting in motion and abandonment
set `state.externalCheckpoint:true`. Further procedures stop as
`unsupported` until `resumeExternal`: the caller must first account for
applicable ordinary effects, observers, command-zone card text, stack
ordering and required state-based checks. Resume acknowledges that work
was performed or was inapplicable. Encounter and scheme checks deliberately
take source/stack facts instead of treating an empty ordinary `Game.stack`
as proof that no command-zone ability exists. Likewise `resolveWalk` is a
resolver callback, **not** permission to bypass priority or counter a trigger.
Do not run ordinary passes across an outstanding format trigger: an ordinary
`Game` alone does not contain the supplemental stack.

Fuel (default 4096) is charged per command and opening card examined. Up to
1024 commands; failure restores the last committed state and events, not
spent fuel. Retry `choiceRequired` from its returned checkpoint with the
selected index; `suspended` needs additional fuel or representable counts.

### Unsupported combinations

No card-text inference, full cross-stack sequencing, continuous
effects, general departure processing, multiple simultaneous
walk triggers, simultaneous bottom ordering of multiple schemes, variant
combinations, Grand Melee, Two-Headed Giant, Supervillain Rumble or Archenemy
Commander. No simulation of shuffling, opening hands, teams' turns, random
rolls, restricted mana or cost modifiers. Supply real procedure boundaries
and a stabilized Game at actual priority; a snapshot cannot authenticate
its externally reported history. Do not use this adapter to continue through
an unrepresented interaction.

`src/judge_formats.rs` verifies the planar special-action window and price,
mana/cost conservation for a payment lane, and the scheme return predicate.
It also verifies the independent top-removal and turn-up decisions used
for every scheme set in motion (701.32b). Deck mutation, batch iteration,
imported facts and JSON are outside those proofs. `tests/judge_planar22.rs`
checks these transitions through the stdin boundary. The departure callback
assumes ordinary loss and priority are already settled, and uses the next
live seat if the active seat left. It does not resolve remaining phenomenon
abilities or simulate an entire multiplayer turn.
