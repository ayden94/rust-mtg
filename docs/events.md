# Replacements, prevention and triggers

The [entry and intervention example](../examples/entry-and-intervention.json)
shows why the order matters. Both players start at 20 life.

1. [Entry](#battlefield-entry) puts two counters on Harbor Observer as it enters.
2. Its trigger creates a [two-point shield](#damage-prevention) and schedules
   a [delayed trigger](#delayed-triggers-and-intervening-conditions) for the end step.
3. At that step, player 0 has at least 19 life. Player 1 responds with damage.
   After prevention, the trigger checks the same condition again.

| Incoming damage | Prevented | Life before resolution | Life after resolution |
| ---: | ---: | ---: | ---: |
| 3 | 2 | 19 | 21 (gain 2) |
| 4 | 2 | 18 | 18 (condition fails) |

To reproduce the second row, change only the `amount` of the `damage` effect
on card 2. The JSON fragments below describe the three mechanisms separately.

[Back to v8 operations](README.md#operations)

## Battlefield entry

`adjudicate.state.entry` is an optional array of trusted replacement descriptors.
For example, the following external effect changes the prospective controller;
the named face may then copy a creature that controller controls:

```json
[
  {"id":7,"controller":0,"permanentType":"creature",
   "effect":{"kind":"control","player":1}},
  {"id":8,"ownFace":"Mirror","optional":true,
   "effect":{"kind":"copyCreature","controlled":true}},
  {"id":9,"ownFace":"Bear",
   "effect":{"kind":"counters","counter":"plus","amount":2}},
  {"id":10,"source":4,"permanentType":"artifact","effect":{"kind":"tapped"}}
]
```

`id` is unique and nonzero within `entry`. `source` identifies a preexisting
battlefield incarnation (not a physical card). A retired source is inactive.
`ownFace` instead registers an intrinsic ability of the named face, including
a copied face; use this only when that name unambiguously identifies the
ability in the supplied snapshot. Without either field the effect is external
and independent of a permanent. `controller` and `permanentType` test the
current prospective entrant, not the original card in hand.

### Apply replacements in order

For each arrival, the engine reapplies the layer projection after each
choice (614.12). It offers applicable control effects before copy effects,
then ordinary effects (616.1b, 616.1c, 616.1e, 616.1f). Rule IDs are listed
in input order within each class. A rule gets at most one application per
entrant; declining `optional` also exhausts that opportunity. Optional
choices use `[false,true]`. Copy choices list preexisting creature IDs in
battlefield array order, never the entrant. They copy the original's
copiable face rather than its counters, damage or later layer adjustments.
Entry observers see the final evaluated face and controller. Replay a
`choiceRequired` command with the whole choice prefix, as for other v8 actions.

### Simultaneous token entry

Set `adjudicate.state.batchChoices` to `true` to enable simultaneous entry
choices and the damage choices below. This opt-in preserves the existing
v8 replay contract: omitted or false retains the earlier explicit stops
for simultaneous entry with descriptors and competing batch rewrites.

For a `token` effect with `count` greater than one, each prospective token
sees the old battlefield plus only itself (614.12, 614.12a). In allocation
order, choose its replacements, including any choices under a changed
controller, and its Aura host if applicable. No peer is available to copy,
even if its own choices were already made. A rule used for one token is
available again for another. All resulting tokens become visible together
before entry notifications. A missing or illegal later choice restores the
command checkpoint, including `nextId`.

### Entry limits

`counters` supports positive `plus` and `minus` quantities. Mixed batches
of moves from different zones, nested replacements for those counter
kinds, competition with intrinsic loyalty/defense placement, and ambiguous
static ability provenance are explicitly unsupported. This is not an Oracle
text interpreter: self-replacement, transforming entry, payable costs,
linked choices and copying arbitrary card text are not
part of the descriptor language. Do not encode them as ordinary effects.

`src/judge_entry.rs` proves the executable minimum-class selector returns
a represented minimal rank or the no-candidate sentinel. The adapter's
eligibility tests, state updates, choices and trigger integration are Rust
code exercised through the CLI; they are not part of that proof.

## Damage prevention

Use a `shield` effect in a resolving spell or ability, or in a trusted
`apply` program. These are alternatives, not three mandatory instructions:

```json
[
  {"type":"shield","instruction":{"kind":"next","subject":{"target":0},"amount":3}},
  {"type":"shield","instruction":{"kind":"eachCreature","amount":1}},
  {"type":"shield","instruction":{"kind":"nextFrom","subject":"controller","source":{"object":7}}}
]
```

| Instruction | What it prevents |
| --- | --- |
| `next` | Damage to one player or permanent across hits until the balance runs out. |
| `eachCreature` | Each creature on the evaluated battlefield at resolution gets a separate prevention balance. |
| `nextFrom` | One entire hit from the specified permanent, even from its independent ability after departure. |

A new incarnation of the same card inherits neither identity. All three
default to expiry at cleanup (CR 615.3–4, 615.6–8, 615.11, 514.2).

Pass the returned state back unchanged. `shields`, omitted when empty, holds
up to 128 records like `{"id":10,"controller":0,"target":{"player":1},"remaining":2}`.
For `nextFrom`, `source` replaces `remaining`. IDs are nonzero, below
`nextId`, and distinct from other shields and replacement IDs. Retired
recipients are inert. In range games the creator must reach the recipient;
`nextFrom` also requires the specified source in range (CR 801.13b).
Legacy damage `prevent`/`reduce` replacements in range games need a source
permanent to establish the prevention controller. With no specified recipient,
both ends of the damage must be in range.

### Allocate prevention across hits

For overlapping effects the affected player or permanent's current controller
chooses among replacement IDs, shield IDs and applicable protection
(`"protection"` or a source-labelled option for a batch). Choices are
rechecked after changes, including redirects. For simultaneous hits on one
recipient, `615.7` options give the number of points to prevent from the
indicated source, leaving a feasible allocation to the other sources. Wide
choices first narrow an inclusive `range`. Replay the whole command with
zero-based choice indices as in [adjudication](README.md). Only damage
left after prevention contributes to damage triggers, poison or lifelink.

With `batchChoices:true`, combat, fight and distributed damage share a
pre-damage pass. Forced redirects can bring different hits into one pool.
When several players have decisions, the first affected player in APNAP
order chooses. A replacement option names `replacement`, `source`, `target`
and the zero-based `packet`; protection names `protection` and `packet`.
A numeric shield ID selects that pool across all eligible hits before the
`615.7` split. Recheck after each choice: a redirect may change the chooser
or make another effect eligible; a used or declined replacement cannot
recur on that packet (614.5, 614.9, 616.1, 616.1f, 616.2). An accepted
`once` damage rule disappears across the whole batch.

### Riders and durations

```json
{"type":"shield","instruction":{"kind":"next","subject":{"player":1},"amount":3,
 "terms":{"duration":"endOfCombat","rider":{"kind":"gainPrevented"}}}}
```

Each shield instruction accepts optional `terms`, also stored on its
shield. For a shield that prevented damage, `gainPrevented` gives its
creator the aggregate prevented amount, not the original damage or the
remaining balance. Alternatives are `{"kind":"gainLife","amount":2}` and
`{"kind":"draw","amount":1}`. Each runs once per shield per damage event,
after damage results including lifelink, before the next instruction.
Ordinary replacements and prohibitions apply; an impossible gain does not
undo prevention (615.5–6). `origin`, when present, identifies the creating
source, distinct from the damage source selected by `nextFrom`.

Use `terms.duration` on shields or `duration` directly on `entry` and
`replacements` records. `endOfStep` expires when this step ends,
`endOfCombat` when the combat phase ends (not when its last step begins),
`endOfTurn` at cleanup, and `game` has no scheduled expiry (500.5–5b,
514.2, 611.2a). Entry and replacement records otherwise persist unless
their source retires or their existing conditions end them. Do not combine
`untilEnd:true` and an explicit duration.

The Verus [debit kernel](../src/judge_shields.rs) bounds allocations and
proves equal reductions to damage and balance. The [suffix kernel](../src/judge_effects20.rs)
proves clipping the sum at the shield balance preserves every feasible
share even across integer overflow. The [CLI cases](../tests/judge_effects20.rs)
exercise Rust eligibility, grouping, timing, and rollback outside those proofs.

Batch changes between damage and another kind and non-damage one-shots
can stop as `unsupported`. Packets retain separate histories, not a general
event tree. The vocabulary does not model unpreventable damage, prevention
triggers, arbitrary rider programs, property-qualified sources, conditional
durations or arbitrary source selection. `nextFrom` takes an explicit
permanent subject, not a general CR 609.7a choice.

## Delayed triggers and intervening conditions

In an [adjudication](README.md) effect program, install a listener
at the point `schedule` executes, not when the spell is cast:

```json
{
  "type": "schedule",
  "instruction": {
    "kind": "next",
    "trigger": {
      "event": "endStep",
      "controlled": true,
      "condition": {"kind": "lifeAtLeast", "amount": 40},
      "effects": [{"type": "win", "subject": "controller"}]
    }
  }
}
```

`controlled` restricts the event actor to the ability controller (here,
that player's end step). `itself` filters object events by source ID.
Ordinary and delayed triggers accept `condition`: `lifeAtLeast` or
`lifeAtMost` with `amount`, `drawsAtLeast` with `count`, `emptyHand` or
`yourTurn`. These concern the controller. Check at the event and again
on resolution, not continuously (603.4).

* `next` is consumed on triggering, not on resolution. A failed initial
  condition leaves it available. `eachThisTurn` can trigger repeatedly
  until cleanup (603.7a–b, 514.2). Waiting abilities share ordinary APNAP
  ordering and command replay (603.3b).
* The resolving spell or ability supplies its controller and source
  (603.7d–e). The trusted `apply` probe has no physical source. Source
  departure can change damage's last-known information without transferring
  the delayed ability.
* Optional `instruction.remember` accepts an object subject, e.g.
  `{"target":0}` during a targeted spell's resolution. It binds `related`
  to that incarnation instead of the later event's related ID. A changed
  face keeps the binding; a new zone identity does not (603.7c, 400.7).
  This does not select targets for the delayed ability.

### Simultaneous events

For `next` on `attacks`, simultaneous attackers are a controller choice
(603.7b). `next` on `enters`, `leaves`, `dies` or `damage` returns
`unsupported`: individual notifications cannot identify the full batch.
`eachThisTurn` accepts those notifications. Gain events supply no related
object. Static replacement and action-permission creators (603.7f–g)
and resolution counts (603.7h) are not encoded.

[Verus](../src/judge_triggers.rs) checks enqueue and retention decisions,
not event production, JSON decoding, or stack execution. The
[CLI tests](../tests/judge_triggers.rs) exercise the integrated behavior.

### Choosing a death and a target

`nextDeath` explicitly opts a one-shot listener into the `dies` batch.
For example, the listener below chooses **one death** if several permanents
die to the same state-based action check. Its controller then chooses **one
target player** when putting the ability on the stack, not when scheduling it.

```json
{"type":"schedule","instruction":{"kind":"nextDeath","trigger":{
  "event":"dies","target":"player","effects":[
    {"type":"change","subject":{"target":0},"kind":"gainLife","amount":2},
    {"type":"move","subject":"related","zone":"exile"}]}}}
```

Death-choice options identify the departing permanents; `related` identifies
the chosen card's *new* incarnation. Controlled/self filters use the evaluated
pre-departure battlefield. Separate instructions that kill permanents one at
a time are separate events. The ordinary `next` descriptor retains its old
`unsupported` result for `dies`. `nextDeath` does not opt other events in.

Ordinary and delayed triggers can specify one mandatory `target` using the
existing target-kind vocabulary. After state-based actions, controllers order
their waiting abilities in APNAP order and select each target as that ability
is stacked. No legal target removes the ability (603.3d); it doesn't unspend
a one-shot. Losing the only legal target before resolution stops the entire
ability (608.2b). A missing or invalid answer does not commit any part of the
interrupted command. Replay the command with the entire choice prefix.

### Reflexive sacrifice and linked exile

`{"type":"reflexiveSacrifice","subject":"source","target":"opponent","effects":[...]}`
offers the resolving ability's controller a choice to sacrifice the indicated
permanent they control. Only an actual sacrifice by **this instruction**
enqueues the separate ability (603.12). `related` binds the resulting zone
identity. The child retains the original source and controller, not the
sacrificed object's controller as a new source; `target` is optional and
chosen at stack placement. This doesn't implement arbitrary retrospective
event predicates, negative reflexive conditions, or repeated payments.

For a printed pair of abilities, `{"type":"linkedExile","slot":1,"subject":{"target":0}}`
marks the resulting exile incarnation with the source incarnation and the
supplied ability-pair slot. `{"type":"linkedReturnToHand","slot":1}` returns
the matching card to its owner's hand (607.1, 607.2a). Use distinct slots
for distinct linked pairs of the same source. Moving the card, even exile to
exile, loses its membership; changing control of the source does not. An
ability already on the stack keeps its source ID even if the source leaves.
The subset requires an ability source, excludes stack cards from linked exile,
and stops on a return involving multiple matches rather than sequentializing
a simultaneous return. Dynamically acquired ability-pair identities, other
linked values, modal triggers, multiple targets and divisions are not modeled.
In limited-range games, typed ordinary/delayed target triggers, `nextDeath`
and linked exile/return stop explicitly: full event participant ranges are
not available at these boundaries (801.7, 801.10).

The [executed Verus kernel](../src/judge_trigger20.rs) bounds batch
multiplicity and checks link identity; it doesn't verify the Rust event
collector, target enumeration, serialization or APNAP loop. See the
[combined layer, choice, identity and rollback CLI cases](../tests/judge_trigger20.rs).
