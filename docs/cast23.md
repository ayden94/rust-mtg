# Casting keyword profiles

`face.cast23` is an ordered list of printed abilities. Unit abilities are
camel-case strings; parameterized abilities are one-key objects such as
`{"ripple":4}`, `{"casualty":2}`, or `{"offspring":{"generic":1}}`.
Positions distinguish multiple instances. To pay an optional cost, list
its index in `proposal.cast23`, once per payment. `specialObjects`,
`payment`, `manaSources`, and `paymentOrder` are the ordinary casting fields.

For example, run this from the worktree with the pinned toolchain:

```sh
cargo run --locked --offline --quiet <<'JSON'
{"version":8,"operation":"adjudicate","state":{"turn":1,"active":0,"priority":0,"players":[{"life":20},{"life":20}],"nextId":2,"objects":[{"id":1,"card":1,"owner":0,"zone":"hand","front":{"name":"Echo","types":["instant"],"cast23":[{"replicate":{"life":2}}],"spell":{"cost":{}}}}]},"actions":[{"actor":0,"action":{"type":"cast","card":1,"proposal":{"cast23":[0,0]}}},{"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]}
JSON
```

The caster has 16 life and three spells on the stack, but only one cast
was counted. The two spell copies can resolve or be countered independently.
All keyword triggers use the common waiting queue, with normal APNAP
placement, priority, targeting and SBA checks. Optional decisions use the
ordinary command `choices` queue. For a free cast during resolution, supply
ordinary **proposals**, in cast order, in the resolving command's `cast23`
array, not on the printed ability. An omitted proposal is `{}`; unused
proposals reject the command. A declined cast consumes no proposal.

## Scope and checkpoints

Keyword spell copies and `identity22.copyFrontSpell` use the same paid
decisions (707.10). For example, paying Squad twice gives both a replicated
creature and the original a Squad trigger. Each makes two tokens. Squad
copies of a double-faced entrant keep both faces and its orientation
(707.8a), using the entry snapshot if the source has left. These are
permanent copies, so they do not inherit the payments or trigger Squad again.

An Evoke copy triggers its own sacrifice. Dash, Blitz and Warp each schedule
the copy's own end-step exit; Dash and Blitz grant haste. Prototype keeps
its inset characteristics, Bestow keeps the Aura choice, and Sneak remembers
the returned attacker's defender. Price picks retain their indices, counts
and chosen objects or players, even under a new controller. A Buyback copy
can move to hand but ceases to exist at the state check. A copy isn't cast:
it pays nothing, doesn't add to cast counts, and doesn't acquire Escape,
Rebound, Suspend haste, Sunburst spending or a caster's Compleated reduction.
This differs from casting a card copy via Cipher or Paradigm.

[The heading ledger](../rules/abilities702.tsv) lists all fifteen behaviors, test
names and individual limits. Spell copies use the original announcements
(including targets, divisions and offspring payments) and allow new targets;
they do not cast again. The copy profile is single-faced, not a mutating,
face-down, split or transforming spell. If an original leaves the stack,
the pending trigger retains the cast-time snapshot, not subsequent retargets.
Offspring uses current copiable values, or the entry snapshot if the source
has left; intervening copy changes before departure aren't preserved in that
fallback. The card-copy cast path uses one front face. Card text that adds
instructions “as you cascade” and external casting permissions outside the
v8 model are not interpreted.

A copied permanent spell keeps its announced X and Impending choice. Preserve
`permanentChoices` on triggers for Evoke, Dash, Blitz, Warp, Prototype or
Bestow even for a regular cast. Older snapshots missing these decisions stop
with `missingPermanentChoices`, or `missingImpendingChoice` for Impending.
An Offspring token instead enters without
any casting decisions and makes its own entry choices. Paid Offspring on a
double-faced, merged or melded entrant is outside the single-face profile.

`state.cast23.casts` and `graves` are turn-local counts, reset by normal
turn advancement. `resolved` tracks controller/name pairs for the entire
game; `recurring` records delayed abilities that survive their source.
Imported midgame checkpoints must include relevant prior history.
Cascade takes a host-recorded zero-based permutation from
`state.cast23.permutations` when at least two cards go to the bottom.
Order refers to the uncast cards in exile order. Missing randomness stops
resolution without committing; no player chooses a random order.

## Verification boundary

`src/judge_cast23.rs` proves the exact count of payments for a given instance,
selection of frozen cast vs. current departure counts, and the unsigned
life loss between two signed totals without overflow. These kernels run in
casting and trigger resolution. Rust, not Verus, establishes the provenance
of their inputs, evaluates faces, schedules triggers, performs payments,
applies movement/replacements, and replays decisions. Checkpoint provenance,
card text transcription, player choices and the randomness source are trusted.
The CLI tests exercise those boundaries; they are not a proof of the whole CR.
