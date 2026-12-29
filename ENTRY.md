# Battlefield entry replacements (v8)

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

For a single arrival, the engine reapplies the layer projection after each
choice (614.12). It offers applicable control effects before copy effects,
then ordinary effects (616.1b, 616.1c, 616.1e, 616.1f). Rule IDs are listed
in input order within each class. A rule gets at most one application per
entrant; declining `optional` also exhausts that opportunity. Optional
choices use `[false,true]`. Copy choices list preexisting creature IDs in
battlefield array order, never the entrant. They copy the original's
copiable face rather than its counters, damage or later layer adjustments.
Entry observers see the final evaluated face and controller. Replay a
`choiceRequired` command with the whole choice prefix, as for other v8 actions.

`counters` supports positive `plus` and `minus` quantities. Simultaneous
entry with registered descriptors, nested replacements for those counter
kinds, competition with intrinsic loyalty/defense placement, and ambiguous
static ability provenance are explicitly unsupported. This is not an Oracle
text interpreter: self-replacement, transforming entry, payable costs,
linked choices, effect durations and copying arbitrary card text are not
part of the descriptor language. Do not encode them as ordinary effects.

`src/judge_entry.rs` proves the executable minimum-class selector returns
a represented minimal rank or the no-candidate sentinel. The adapter's
eligibility tests, state updates, choices and trigger integration are Rust
code exercised through the CLI; they are not part of that proof.
