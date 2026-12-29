# Native mana-growth shortcut (v8)

`growthShortcut` takes the same `state`, `proposal`, `responses`, optional
`intervention` and `fuel` shape as [shortcut](SHORTCUT.md). Unlike an exact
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

Under 733.2a–c the other player must explicitly accept, or shorten to
`{"type":"shorten","actor":1,"round":3,"actionIndex":2}` (seat 1 example).
This requests three completed cycles, then stops before seat 1's pass:
the artifact is tapped, its ability is on the stack and the fourth mana
credit has **not** been added. Without an intervention the result is a
`choiceRequired` checkpoint. Retry the original request with a legal
`mana` action by the responder to intervene. A pass is not a changed choice;
other intervention kinds are explicitly outside this profile.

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
