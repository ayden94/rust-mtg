# M26: individual turns at a multiplayer table

Send this request to `rust-mtg` on stdin. The two `check` commands run
untap and reach upkeep on distinct markers. Seat 0 then passes on marker 1.
The returned `state.priority` is 1; marker 2 still has priority at seat 4.

```json
{
  "version":8,"operation":"adjudicate",
  "state":{
    "players":[{"life":20},{"life":20},{"life":20},{"life":20},{"life":20},
               {"life":20},{"life":20},{"life":20},{"life":20},{"life":20}],
    "active":0,"priority":0,"turn":1,"step":"untap","nextId":1,"objects":[],
    "seats26":{"kind":"grandMelee"}
  },
  "actions":[
    {"actor":0,"marker":1,"action":{"type":"check"}},
    {"actor":4,"marker":2,"action":{"type":"check"}},
    {"actor":0,"marker":1,"action":{"type":"pass"}}
  ]
}
```

## Seat profiles

Use one optional `state.seats26` in `adjudicate` or `range`. These profiles
support 3–32 original seats. Omit `range`; the normalized `range:1` enables
the existing limited-range machinery. The per-seat radii below supersede it.
Increasing seats go left. `rangeSeats` is frozen at turn start and includes
any seat that left during that turn. Keep the whole checkpoint on replay.
Do not add `teams26` or `formats26`: those combinations stop as
`unsupported` before opening markers or deriving radii. Emperor uses
`variant:"teams"` **without** `teams26`. The bridge suite covers seat
31 as an observer, attacker, cleanup player and priority holder.

* `{"kind":"unequal","radii":[2,1,0,1,1]}`: one unsigned byte per original
  seat, indexed by observer, not by current position. This applies to
  range questions, targeting, ordinary subject effects, damage redirects,
  observer visibility, sourced layers, characteristic queries, attachments,
  the world rule and limited win conversion (801). Fight checks both
  subjects against the resolving controller's radius; the creatures remain
  the damage sources. Dethrone compares live players in the ability
  controller's range, including ties. `{"type":"drawGame"}`
  as a resolving effect removes the controller and local players (801.15);
  `lost` denotes departure, `drewGame:true` distinguishes a draw.
* `{"kind":"emperor","emperors":[1,4]}`: set `variant:"teams"` and give
  seats 0–5 teams `[0,0,0,1,1,1]`. Supply the randomly selected starting
  emperor as `active` on turn one. Equal contiguous blocks of at least
  three are required; for even widths the emperor occupies the earlier
  middle seat. Derived radii for three are `[1,2,1]`, for four `[1,3,2,1]`
  (809.2–4,6). Attack only adjacent opponents, including via planeswalkers
  or battle protectors. An emperor's loss or draw includes the team; losing
  a general alone does not eliminate it. Last-team victory includes former
  teammates (104.2c, 809.5). No shared turns or pooled resources.
  Each creature gains deploy before ability removal. Use ordinary `activate`
  with the appended ability index, e.g. `{"actor":1,"action":{"type":"activate",
  "source":7,"ability":0,"proposal":{"targets":[{"player":2}]}}}` for a
  creature with no printed abilities. It costs a tap at sorcery timing,
  uses the stack, rechecks a teammate target, and grants layered control
  without changing ownership (804.2).

## Grand Melee (807)

Use ordinary unaffiliated players, 4–32, normally ten or more. Omitted
`markers` is opening only, before any untap. The engine numbers markers
from 1 every four seats beginning with `active`. On resume `markers.focus`
names the turn represented by the regular Game fields. `markers.others`
stores each other `number`, `active`, `turn`, `step`, `priority`, `passed`,
`stack`, `combat`, `rangeSeats`, `skipSteps`, `extraTurns`, `cleanupPriority`
and `blocked`. There is one shared object namespace, player list and board.

Select a marker with command-level `marker`. A priority action with several
possible stacks asks for a zero-based `choices` index in marker-number order
(807.5b); other commands default to focus. A stack is local to those within
one seat of its marker or any stacked controller. Only those seats pass.
Spell targets must be on that stack. Casting, activation and resolution
keep generated triggers there; otherwise concurrent priority can request a
trigger-stack choice. Missing decisions roll back the command, including
focus. Attacks go left only (803.1a). Cleanup hands off the marker or parks
it while another marker is within three seats to the left. Fresh turns stop
at `untap`; send `check` for each, as at opening.

`removals` records outstanding designations (duplicates matter). A marked
waiting marker disappears immediately; an active one finishes its turn.
Repeated designations transfer right. Departed active seats remain anchors;
waiting holders pass immediately. `deferred` records extra turns owed before
the recipient's next ordinary turn. A waiting marker can pass to someone
already taking a turn. It remains blocked until the leading marker is clear.
For two markers at the same distance to the right, this profile breaks
the tie by lower marker number, independently of stack focus. After a
departure or handoff, newly clear turns start immediately at `untap`.
When the last running marker retires, resolve all transferred removal
designations before choosing among the remaining, unobstructed turns.
Two waiting markers at the same seat stop at `multipleWaitingMarkers`.
Turn counters and passes are per marker. A departure filters each stack's
passes to surviving local voters, regardless of the focused marker.

## Verification and limits

`src/judge_seats26.rs` proves observer-indexed reach using `judge_range`,
the four-seat quotient, designation deficit and the universal gap predicate.
The existing verified pass decision now accepts 32-bit seat masks. The
adapter computes the seats, gaps, role layout and marker candidates. JSON,
imported history, human decisions, trigger provenance, handoff, control,
and other adapter mutations are not proved by those arithmetic contracts.
Run `cargo test --locked --offline --test judge_seats26` for CLI replay,
generated rings, interaction and rejection cases.

This is serialized interleaving of trusted checkpoints, not network
concurrency. Supply real seating, starting choices, and legal prior histories.
It does not infer card text, authenticate past marker moves, implement
shared-team turns, planar exceptions, or certify mandatory loops. With
fewer than four survivors one final turn stream remains. No local priority
recipient, unbound temporary layers/shields/replacements/entry effects or
per-turn delayed triggers across multiple markers stop as `unsupported`.
Do not infer general simultaneous cross-combat history, overlapping
turn-specific resource/loyalty accounting, or arbitrary multi-event
trigger provenance. Imported `waiting` frames have no causal stack tag.
Existing unsupported range cases such as linked exile and delayed targeted
triggers remain outside this contract.
