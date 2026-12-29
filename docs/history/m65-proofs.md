# M6.5 proof correspondence

Of 81 named Lean theorems, 61 have a corresponding Rust core property and
20 require additional premises. This is a review of statements, not a proof
that the two engines agree on every input. Start with the [grade definitions](#how-to-read-the-ledger)
then check the [individual rows](#theorem-ledger).

The audit compares Rust M6.5 (`281aa3e`) with
`lean-mtg@13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2`. For Rust M6
(`03d3341`), see the [earlier sample](proof-comparison.md). For v8, see
the [integrated contract map](../verification.md#contract-map).

## Reproduce the audit

From this repository, with the pinned Lean checkout in `../lean-mtg`:

```sh
audit="$PWD/tools/AuditLean.lean"
(cd ../lean-mtg && lake build --wfail && lake env lean "$audit")
RUSTFLAGS='-D warnings' cargo verus focus --locked -- --no-cheating
cargo test --locked --all-targets
export LEAN_MTG_BIN="$PWD/../lean-mtg/.lake/build/bin/mtg"
fixtures=$(printf '%s:' conformance/*.json)
MTG_CONFORMANCE_FIXTURES=${fixtures%:} \
  cargo test --locked --test v1 --test conformance -- --ignored
```

The Lean audit reads the imported `Mtg` environment. It excludes generated
projection functions and internal declarations. It recovered all 81 explicitly
named source theorems in 17 modules (72 public, 9 private), versus the earlier
sample of 28. Eight use no axioms, 26 use `propext` alone, 21 also use
`Quot.sound`, and 26 additionally use `Classical.choice`. The audit fails
on a new project axiom or an unexpected dependency such as `sorryAx`.
It does not certify that the rules themselves model tabletop Magic correctly.

## Boundaries

`src/main.rs` still excludes `protocol` and the CLI entry point from Verus.
Verified executable kernels are called by the protocol; there is no second
game interpreter. The CLI's serde mappings, initialization, interpretation of
rule text, validation predicates, trace rendering and dispatch are not
verified just because a callee is. All claims assume the pinned compiler,
Verus, vstd, solver and enough time and space to run. Neither process I/O
nor absence of allocation failure is a theorem.

* **Numbers.** `numbers::extend` interprets low-first base-2³² limbs with
  a signed high part. `unsigned` verifies digit carry and borrow, canonical
  output and underflow. `Signed::calculate` and `apply_effect` use that
  representation for signed totals, including the checked `i64` route and
  its exact fallback. The v1 effect, v3 spells, v4 life effects and player
  damage share the dispatcher. Zone IDs and additional token IDs use the
  verified successor. `payments::value` uses the same magnitude. These
  proofs do not assume that a `BigInt` operation implements this arithmetic.
  `numbers::multiply` proves the schoolbook product and normalization used
  for v5 mana and damage scaling and the finite replay budget check.
  The adapters do trust `num-bigint` to import/export signs and limbs and
  to provide canonical IDs. Different noncanonical limb strings need not
  compare equal. JSON digit limits and parser differences still apply.
* **Other representations.** The turn and continuation kernels interpret
  arbitrary-length little-endian **bytes**, not `usize` fuel or a `u64`
  turn number. The adapter is responsible for byte conversion, cursor and
  seat mappings, handoff of untouched payloads and serialization. The
  mapping between the v4 wire state and abstract resource lanes, conversions
  at native fast-path entry and exit, and remaining arithmetic in the
  protocol are not theorems about `num-bigint`.
* **Observations.** Multiple passing comparisons establish agreement only
  on those inputs. None of the grades below is a claim that the two JSON
  processes are bisimilar, nor that every state is reachable in a game.

## How to read the ledger

Compare properties of the **typed kernels**, not their wire encodings.
`E` (equivalent) means that the stated conclusion follows for the same
domain after matching the data representations. A stronger guarantee is
counted only once. `C` (conditional) means that there is an additional
premise beyond that representation correspondence. A bounded property,
a strictly weaker conclusion, an observation only, or no implementation
would instead be `B`, `P`, `T`, or `M`. The grading is a review of
the two checked statements, **not** a mechanical proof translating Lean
terms to Verus. Rows sharing a proof do not represent independent proofs.
Private helpers are marked `*`. Names omit the leading `Mtg.`.

### Where the conditions matter

* **v2 and v3.** `zone_kernel` proves preservation starting from a
  well-formed board, not validation of any submitted snapshot. Card and
  counter invariants are parameters; moves require the latter to admit
  the empty list. `after_shuffle` proves order and multiset preservation
  for any permutation, even if IDs coincide. Only its structural validity
  conclusion needs a valid input. `finish_shuffle` identifies the actual
  output with that construction using the unchanged non-library subsequence.
  `replay` either returns a trace with unchanged life or identifies the
  successful prefix and rejected action without exposing a partial board.
  `turn` transfers the rest of the snapshot as an opaque payload; a
  checked admission into `advance_from` is not proof of the positive-fuel
  v3 outer loop. Neither view filtering nor a viewer argument authenticates
  the caller.
* **v4.** `perform` and `continue_from` refine the specification **if**
  the concrete closures implement the supplied resource projections,
  tick function and action core. The proofs do not assert that such a
  model automatically exists for every Rust closure. `continue_add` is
  induction on the natural fuel, with the prefix trace retained once.
  The mana law requires affordability; the damage law requires exactly
  one positive protected mark. Removed marks stay removed. Mana carried
  across a step boundary is discarded, not restored.
* **v5.** `close` compares full state encodings; it does not compare only
  mana. `replay_lift::guarded_replay` derives the arbitrary-offset edge
  law from an observed priority-to-priority path and the v4 reserve laws.
  `certified_jump` proves that running `n` rounds from offset `k` ends at
  offset `k + n`, for independent natural numbers `k` and `n`. It also
  proves the zero-start case and a prefix within the next round. The
  path, action models and round-trip law for the codec on that path and
  its shifts are premises. The adapter still constructs these inputs;
  it does not supply a checked proof of codec fidelity or of every
  concrete callback. Exact recurrence needs a deterministic closed
  segment, not the growth conditions.
* **Adjudication.** `authorize` and `record` enforce the input and output
  halves of a replay edge around the live `combo::run` call. The mapping
  from actions, trace tags, priority, potential activations and responder
  identity to the typed arguments is outside Verus. Given those arguments,
  `classify` needs a trigger resolution and no disqualifying signal for a
  mandatory certificate. `decide` cannot award a draw to voluntary or
  uncertified evidence. Potential intervention defers a mandatory draw
  unless both players decline. Checkpoint authorization is distinct from
  checking that an alternative differs and executing it legally. `halt`
  has no draw constructor: budgets suspend, and `NoInvariant` is unknown.
  Finite fallback is not an unbounded certificate.
* **v6.** The face kernel consumes the actual owned object, retaining its
  ID, definition, zone and controller even on failure. Turning a card up
  requires a cost and a successful payment result. The controller lookup,
  card-type predicates, selection of costs and ordering of option IDs are
  adapter responsibilities. The payment kernel proves exact acceptance
  and conservation; the cost locker proves necessity on success. Combat
  sequencing, simultaneous damage and general layer evaluation are not
  newly claimed as theorems. v7 has no matching Lean card-fidelity theorem.

## Theorem ledger

Read each grade with its scope. Lines refer to the pinned Lean source;
`Mtg.` is omitted from module and declaration names.

| Lean module:line | Declaration | Grade | Rust anchor | Scope |
| --- | --- | :---: | --- | --- |
| Combo.Engine:216 | `Combo.act_addManaReserve` | C | `combo_runner/reserve::act_add_mana_not_ended` | one action with affordable mana; see callbacks above |
| Combo.Engine:236 | `Combo.act_addMarkReserve` | C | `combo_runner/reserve::act_add_mark_reserve` | one protected, positive damage mark; same action callback |
| Combo.Engine:256 | `Combo.advance_zero` | C | `combo_runner::continue_from, stopped, continue_add` | arbitrary natural fuel; deterministic tick, phase and trace projections |
| Combo.Engine:260 | `Combo.continue_input`\* | C | `combo_runner::continue_from, stopped, continue_add` | arbitrary natural fuel; deterministic tick, phase and trace projections |
| Combo.Engine:273 | `Combo.continue_add` | C | `combo_runner::continue_from, stopped, continue_add` | arbitrary natural fuel; deterministic tick, phase and trace projections |
| Combo.Reserve:37 | `Play.pool_cap_of_within`\* | E | `combo_runner/reserve::partition` | pointwise on both players and all six colours, under affordability |
| Combo.Reserve:45 | `Play.pool_within_plus`\* | E | `combo_runner/reserve::partition` | pointwise on both players and all six colours, under affordability |
| Combo.Reserve:55 | `Play.pool_subtract_plus`\* | E | `combo_runner/reserve::partition` | pointwise on both players and all six colours, under affordability |
| Combo.Reserve:61 | `Play.PlayerMana.cap_of_within` | E | `combo_runner/reserve::partition` | pointwise on both players and all six colours, under affordability |
| Combo.Reserve:66 | `Play.PlayerMana.within_plus` | E | `combo_runner/reserve::partition` | pointwise on both players and all six colours, under affordability |
| Combo.Reserve:70 | `Play.PlayerMana.subtract_plus` | E | `combo_runner/reserve::partition` | pointwise on both players and all six colours, under affordability |
| Combo.Reserve:74 | `Play.PlayerMana.plus_assoc` | E | `combo_runner/reserve::mana_monoid` | pointwise lane identity and associativity |
| Combo.Reserve:78 | `Play.PlayerMana.plus_empty` | E | `combo_runner/reserve::mana_monoid` | pointwise lane identity and associativity |
| Combo.Reserve:82 | `Play.PlayerMana.scale_zero` | E | `replay_lift::scale_add` | zero and distribution over an arbitrary natural sum |
| Combo.Reserve:85 | `Play.PlayerMana.scale_add` | E | `replay_lift::scale_add` | zero and distribution over an arbitrary natural sum |
| Combo.Reserve:135 | `Combo.Preparation.restore_cursor` | E | `combo_runner/reserve::restore` | restoration changes resources, never the cursor payload |
| Combo.Reserve:140 | `Combo.State.addManaReserve_assoc` | E | `combo_runner/reserve::mana_monoid, plus` | lift through the mana field only |
| Combo.Reserve:144 | `Combo.State.addManaReserve_empty` | E | `combo_runner/reserve::mana_monoid, plus` | lift through the mana field only |
| Combo.Reserve:147 | `Combo.mapMarks_add`\* | E | `replay_lift::shift_laws` | damage map composition and zero shift for the same ID |
| Combo.Reserve:158 | `Combo.State.addMarkReserve_assoc` | E | `replay_lift::shift_laws` | damage map composition and zero shift for the same ID |
| Combo.Reserve:163 | `Combo.State.addMarkReserve_zero` | E | `replay_lift::shift_laws` | damage map composition and zero shift for the same ID |
| Combo.Reserve:173 | `Combo.State.prepare_addMana` | C | `combo_runner/reserve::partition, act_add_mana_reserve` | core and bank recombination under resource projections |
| Combo.Reserve:183 | `Combo.Preparation.restore_addMana` | C | `combo_runner/reserve::partition, act_add_mana_reserve` | core and bank recombination under resource projections |
| Combo.Reserve:190 | `Combo.State.prepare_addMark` | C | `combo_runner/reserve::split_mark, act_add_mark_reserve, deleted_mark` | protection and singleton selection are supplied by the adapter |
| Combo.Reserve:208 | `Combo.State.prepare_mark` | C | `combo_runner/reserve::split_mark, act_add_mark_reserve, deleted_mark` | protection and singleton selection are supplied by the adapter |
| Combo.Reserve:214 | `Combo.Preparation.restore_addMark` | C | `combo_runner/reserve::split_mark, act_add_mark_reserve, deleted_mark` | protection and singleton selection are supplied by the adapter |
| Loop.Certificate:52 | `Loop.certified_jump` | C | `replay_lift::certified_jump, loop_certificate::exact_jump` | closure, guarded replay and state codec; not a theorem for arbitrary CLI bytes |
| Loop.Growth:17 | `Loop.Growth.shift_cursor` | E | `replay_lift::shift_laws` | phase preservation, zero and composition on both forms of growth |
| Loop.Growth:21 | `Loop.Growth.shift_zero` | E | `replay_lift::shift_laws` | phase preservation, zero and composition on both forms of growth |
| Loop.Growth:25 | `Loop.Growth.shift_add` | E | `replay_lift::shift_laws` | phase preservation, zero and composition on both forms of growth |
| Loop.Growth:50 | `Loop.Growth.damageGuard`\* | C | `replay_lift::guard, lift` | indestructibility and ID selection passed into the model |
| Loop.Growth:65 | `Loop.Growth.step_lift`\* | C | `replay_lift::lift, guarded_replay, certified_jump` | priority-to-priority edges, observed trace and codec laws |
| Loop.Growth:109 | `Loop.growing_repetition` | C | `loop_certificate::growing_jump, replay_lift::certified_jump` | independent starting offset and count under guarded observation and codec laws |
| Loop.Growth:126 | `Loop.growing_from_start` | C | `replay_lift::lift, guarded_replay, certified_jump` | priority-to-priority edges, observed trace and codec laws |
| Loop.Replay:58 | `Loop.replayStep_witness` | C | `loop_certificate::authorize, record` | decision, priority input and exact action result in both directions; boundary is projected by replay::step |
| Loop.Replay:72 | `Loop.replayStep_of_witness` | C | `loop_certificate::authorize, record` | decision, priority input and exact action result in both directions; boundary is projected by replay::step |
| Loop.Replay:98 | `Loop.exact_repetition` | C | `loop_certificate::exact_jump` | deterministic segment and faithful encoding of equal endpoints |
| Loop.Shortcut:122 | `Loop.draw_needs_mandatory_certificate` | C | `loop_certificate::classify, cannot_activate, decide` | draw requires mandatory evidence; trace decoding and candidate scan are external |
| Mechanics.Casting:71 | `Mechanics.LockedCost.pay_requiresExact` | C | `payments::lock, pay, progression::pay_exact` | payment necessity at the locked-cost boundary; protocol option sorting and lane mapping external |
| Mechanics.Faces:108 | `Mechanics.FacedObject.transform_preservesObject` | E | `face_transition::Object::transform` | same owned generic ID before and after every successful transform |
| Play.Engine:60 | `Play.advance_zero` | E | `turn::advance_from` | zero fuel leaves the state and trace intact at the kernel boundary |
| Proofs.Life:5 | `applyLifeEffect_preservesOtherPlayer` | E | `numbers::apply_effect` | all represented signed totals and natural amounts; exact target and other player |
| Proofs.Life:10 | `applyLifeEffect_updatesTarget` | E | `numbers::apply_effect` | all represented signed totals and natural amounts; exact target and other player |
| Proofs.Move:5 | `MoveSpec.preservesWellFormed` | E | `zone_kernel::move_one, preserves` | well-formed input; arbitrary valid card and counter predicates admitting empty counters |
| Proofs.Move:10 | `MoveSpec.preservesPhysicalCards` | E | `zone_kernel::move_one, cards` | full physical payload multiset |
| Proofs.Move:19 | `MoveSpec.freshObjectId` | E | `zone_kernel::moved_spec, move_one` | fresh cursor, old ID absent and empty counters |
| Proofs.Move:27 | `MoveSpec.removesOldObjectId` | E | `zone_kernel::moved_spec, move_one` | fresh cursor, old ID absent and empty counters |
| Proofs.Move:42 | `MoveSpec.resetsCounters` | E | `zone_kernel::moved_spec, move_one` | fresh cursor, old ID absent and empty counters |
| Proofs.Move:52 | `MoveSpec.preservesLife` | E | `zone_kernel::replay` | unchanged life payload, in particular on a single move |
| Proofs.Move:57 | `MoveSpec.advancesAllocator` | E | `zone_kernel::successor, numbers::successor` | new cursor equals the old cursor plus one |
| Proofs.Play:5 | `Play.firstTurnUpkeep_skipsDraw` | E | `turn::advance_turn` | first turn upkeep and arbitrary-length cleanup number |
| Proofs.Play:10 | `Play.cleanup_advancesTurn` | E | `turn::advance_turn` | first turn upkeep and arbitrary-length cleanup number |
| Proofs.Play:14 | `Play.firstPass_handsOff` | E | `turn::pass_priority, end_step` | legal priority pass; preserve stack and directed events |
| Proofs.Play:20 | `Play.secondPass_nonempty_resolves` | E | `turn::pass_priority, end_step` | legal priority pass; preserve stack and directed events |
| Proofs.Play:26 | `Play.secondPass_empty_advances` | E | `turn::pass_priority, ended, advances, progression::successor` | exact next turn for all ten steps, empty mana, begin-step cursor and ordered events |
| Proofs.Play:32 | `Play.lossOutcome_bothLose` | E | `turn::loss_outcome` | signed life totals and failed draws for both players |
| Proofs.Play:38 | `Play.lossOutcome_neitherLoses` | E | `turn::loss_outcome` | signed life totals and failed draws for both players |
| Proofs.Play:44 | `Play.sba_lossStopsPriority` | E | `turn::check_sba` | a loss terminates play, otherwise requested priority is restored |
| Proofs.Play:49 | `Play.sba_liveGrantsPriority` | E | `turn::check_sba` | a loss terminates play, otherwise requested priority is restored |
| Proofs.Play:54 | `Play.ManaCost.exactPayment` | E | `payments::pay, progression::pay_exact` | exact acceptance and per-lane plus total conservation |
| Proofs.Play:59 | `Play.ManaPool.subtract_conservesTotal` | E | `payments::pay, progression::pay_exact` | exact acceptance and per-lane plus total conservation |
| Proofs.Play:66 | `Play.automaticStatus_isSuspended` | E | `turn::status_for, advance_from` | automatic cursor and empty-trace suspension at zero fuel |
| Proofs.Play:70 | `Play.advance_zero_automaticSuspends` | E | `turn::status_for, advance_from` | automatic cursor and empty-trace suspension at zero fuel |
| Proofs.Shuffle:6 | `reordered_inLibrary`\* | E | `zone_kernel::after_shuffle, member` | every element of any library permutation belongs to that library |
| Proofs.Shuffle:11 | `afterShuffle_libraryOrder` | E | `zone_kernel::after_shuffle, library_prefix` | library projection equals the supplied permutation, without a unique-ID premise |
| Proofs.Shuffle:29 | `afterShuffle_otherZone` | E | `zone_kernel::after_shuffle, outside_projection` | every other zone retains its original subsequence for any library permutation |
| Proofs.Shuffle:47 | `ShuffleSpec.preservesObjects` | E | `zone_kernel::shuffle, permutation, shuffled` | all objects, well-formedness, requested order, other zones |
| Proofs.Shuffle:52 | `ShuffleSpec.preservesWellFormed` | E | `zone_kernel::shuffle, permutation, shuffled` | all objects, well-formedness, requested order, other zones |
| Proofs.Shuffle:57 | `ShuffleSpec.matchesOrder` | E | `zone_kernel::shuffle, permutation, shuffled` | all objects, well-formedness, requested order, other zones |
| Proofs.Shuffle:65 | `ShuffleSpec.preservesOtherZone` | E | `zone_kernel::shuffle, permutation, shuffled` | all objects, well-formedness, requested order, other zones |
| Proofs.Shuffle:72 | `StepSpec.preservesWellFormed` | E | `zone_kernel::step, apply, replay` | move and shuffle preserve validity and cards |
| Proofs.Shuffle:78 | `StepSpec.preservesPhysicalCards` | E | `zone_kernel::step, apply, replay` | move and shuffle preserve validity and cards |
| Proofs.Visibility:5 | `GameState.viewFor_visibleOnly` | E | `zone_kernel::descriptions, visible_to` | filtered descriptions only, no wire authentication claim |
| Rules.Extraction:33 | `Extracts.sourceId` | E | `zone_kernel::locate` | first occurrence of the exact source ID |
| Rules.Extraction:39 | `Extracts.perm` | E | `zone_kernel::extract_perm` | removing any valid occurrence preserves the remaining multiset plus that object |
| Rules.Move:70 | `GameState.freshId_isNew` | E | `zone_kernel::moved_spec` | new ID absent from every valid input board |
| Rules.Move:76 | `placeObject_perm_cons` | E | `zone_kernel::place_perm` | any valid insertion index, including both legal placements |
| Rules.Move:83 | `afterMove_wellFormed` | E | `zone_kernel::relocation, preserves` | well-formed board and admissible ordinary move |
| Rules.Shuffle:46 | `filterPartition_perm`\* | E | `zone_kernel::partition_perm` | every element type and predicate; applied to the target library |
| Rules.Shuffle:58 | `afterShuffle_perm` | E | `zone_kernel::after_shuffle, partition_perm` | any library permutation preserves the entire object multiset |
| Rules.Shuffle:64 | `afterShuffle_wellFormed` | E | `zone_kernel::after_shuffle, transport_validity` | every library permutation preserves validity of a well-formed input |
