# Shared team turns on v8 `adjudicate`

Send this JSON on stdin to `cargo run --locked --offline --bin rust-mtg`.
Both teams pass during upkeep. The active team chooses seat 1 to draw
first, then seat 0 draws. The result is `applied`, `committed:2`, step
`draw`, priority 0, and one card in each active player's hand.

```json
{
  "version":8,"operation":"adjudicate",
  "state":{
    "variant":"teams","teams26":{},"active":0,"priority":0,
    "step":"upkeep","turn":1,"nextId":100,
    "players":[{"team":9,"life":20},{"team":9,"life":20},
               {"team":4,"life":20},{"team":4,"life":20}],
    "objects":[{"id":1,"card":1,"owner":0,"zone":"library","front":{}},
               {"id":2,"card":2,"owner":1,"zone":"library","front":{}}]
  },
  "actions":[{"actor":1,"action":{"type":"pass"}},
             {"actor":3,"action":{"type":"pass"},"choices":[1]}]
}
```

Omit `choices` to get `choiceRequired` for actor 0, options `[0,1]`
(805.6a). Replay only the second command from the returned state, keeping
the entire answer prefix. No partial draw, identity or trigger commits.

## Snapshot and commands

* Use 3–32 seats in contiguous team blocks, starting at a team boundary,
  rightmost member first. Team labels are arbitrary `u8`s. The first
  surviving member represents the team for `active`, `priority`, `passed`
  and joint decisions (805.1–2). An eliminated active team keeps its turn
  anchor until cleanup. No input `outcome`. Omitting `teams26` preserves
  individual turns. This is not `operation:"team"`.
* Any live teammate may act at team priority or report one **whole-team**
  pass. One uninterrupted round resolves one stack item or advances play.
  Hands, mana, controllers, land allowances, costs and targets are personal.
  Untap, sickness, upkeep, draw and cleanup use the active team. The primary
  submits one `cleanup.discard` array containing each player's exact excess
  in that owner's top-first order (805.4–5, 514.1).
* Order choices select the next member by index among remaining seats.
  Team APNAP applies to draws, legend and protector choices, clash,
  villainous choices and competing affected players in batch damage.
  Order pending triggers **across controllers** per team, bottom first
  (805.6–7). Each controller still chooses their own targets.
* Primary submits `attack` for all active controllers and `block` for
  all members of a defending team, in defending-team order. Per-player
  attack limits remain personal; companions, requirements and menace are
  checked jointly. Announce a specific player, planeswalker or battle for
  each attacker. A teammate can block for the attacked player. The active
  primary submits both sides' agreed `assign.hits`, attackers first, then
  blockers, for one simultaneous damage batch (805.10). `attackingPlayer`
  requires a blocking source with one current attacker; `defendingPlayer`
  uses the attacker's recorded defender or current player attack.
* Ordinary shared games lose players individually and award surviving-team
  victory to all its members, including departed ones (104.2c, 800.4).
  For two adjacent pairs use `"teams26":{"twoHeadedGiant":true}`. Supply
  equal life (initially 30), poison and departure status on both seats
  of each pair. These are mirrors, not additive contributions. Damage is
  individual; life and poison changes update both. Either head's life,
  win or loss prohibition applies to both. The starting team skips its
  first draw step. Concession, failed draw, life ≤ 0 or poison ≥ 15
  eliminate the pair; simultaneous team losses draw (810.6–10, 704.6).

## Typed programs

Inside a spell, ability or trusted `apply`, use
`{"type":"teams26","instruction":{"kind":"drawEach","count":2}}` for
each live player's consecutive draws, or `{"kind":"activeChange",
"change":"loseLife","amount":1}` as the instruction for a single active
player chosen by the controller at resolution (805.9). A step trigger may
add `"teams26":{"opponentsOnly":true,"kind":"loseLife","amount":1}`:
one instance per active opponent, appending that player's change to
`effects`. Omit `opponentsOnly` for every active player (805.4d).

`{"kind":"schedule","players":[0,1],"action":"extraTurn"}` applies once
per distinct affected team per instruction (805.8). Other actions:
`"skipTurn"`, `{"skipStep":"upkeep"}` and `"extraCombatAndMain"` during
an active team's main phase. Keep returned `extraTurns`, `resumeAfter` and
the `teams26` queues on replay. Existing `extraTurn` for a single seat
also grants its team the turn.

## Evidence and limits

`src/judge_teams26.rs` proves first-live primary and first cyclic successor
selection from the supplied roster and representative flags. Execution
also uses the existing pass-mask, signed life and commit kernels. The
adapter's roster projection, JSON, history, player consent, card facts,
choices, combat search, event order and complete transitions are not
proved. `cargo test --locked --offline --test judge_teams26` drives the
actual CLI, including generated rotation and damage/SBA combinations.

For multiplayer Archenemy, combine `teams26:{}` with the scheme supplement
in [formats26](formats26.md). The archenemy is a one-player team. The
heroes share priority and order their triggers together, but each ability's
controller chooses its targets. `tests/judge_bridge26.rs` exercises this
combination, including a departing primary and a replayed target decision.

Start after setup. No shared mulligan procedure, range or `seats26` combination,
team mind control, arbitrary added phases, delayed per-player step
programs, missing combat history, or automatic inference of card text.
This does not import the standalone `team` operation's joint payment,
life-setting, poison prohibitions or larger Giant variants. Existing v8
combat, replacement and departure stops still apply. The host collects
joint decisions and authenticates the trusted snapshot and resolver inputs.
