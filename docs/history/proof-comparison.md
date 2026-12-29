# Proof correspondence at M6

Rust M6 (`03d3341`) reported 13 Verus items. The Lean comparison sampled
28 theorems at `ayden94/lean-mtg@13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2`.
These counts measure different things. Runtime paths called the checked
functions, but the protocol adapters and BigInt fallbacks lay outside the
M6 proofs. For the later audit, see the [M6.5 theorem ledger](m65-proofs.md).

## Properties by scenario

| Scope | Lean contract | Rust contract and gap |
| --- | --- | --- |
| M0 life | `applyLifeEffect_updatesTarget` and `applyLifeEffect_preservesOtherPlayer` for Lean integers | `apply_delta` proves both on every successful `i64` transition and proves `None` means overflow. The fallback and JSON adapter are exercised by tests, not proved. |
| M1 movement | `MoveSpec` proves freshness, retirement of the old ID, physical-card permutation, counter reset, life and well-formedness preservation. `ShuffleSpec` proves permutation, order and unaffected zones. `viewFor_visibleOnly` constrains emitted objects. | `advance_cursor` proves bounded cursor increment or overflow. It does not prove freshness relative to an input collection, movement, shuffle, replay atomicity, or visibility. |
| M2 turn and priority | `cleanup_advancesTurn`, `firstPass_handsOff`, and the second-pass theorems cover modeled state transitions; `advance_zero_automaticSuspends` constrains the suspension boundary. | `next_step` and `pass` prove decision results, not cursor updates, full turn bookkeeping or the runner. `settle_losses` proves outcomes for explicit loss flags, not that the flags are determined correctly from a whole game. |
| M2/M5 payment | `ManaCost.exactPayment`, `ManaPool.subtract_conservesTotal`, and `LockedCost.pay_requiresExact` connect accepted payment and the balance predicates. | `pay_exact` proves accepted bounded payment has the required colored lanes and exact total, and that returning a remaining pool conserves each lane and the total. Cost locking and unbounded fallback are outside the proof. |
| M3 reserve and suspension | `act_addManaReserve`, `act_addMarkReserve`, and `continue_add` relate full replay states under guarded shifts or extra fuel. | No corresponding v4 state or fuel theorem. |
| M4 recurrence and adjudication | `exact_repetition`, `growing_repetition`, and `certified_jump` quantify over all repeat counts; `draw_needs_mandatory_certificate` constrains drawn outcomes. | `cap_mana` verifies the bounded cap; `affordable_offset_preserves_mana_core` proves an arithmetic reserve lemma for arbitrary natural offsets. No end-to-end replay/shift, damage reserve, jump, or adjudication theorem. |
| M5 combat and facing | `transform_preservesObject` states checked transformation preserves the object ID. It is not a general combat proof. | Object-ID preservation on facing and combat sequencing were sampled by CLI regressions, not proved. The bounded cursor increment proof is reused for *new* object allocation, which is a separate claim. |
| M6 catalog | No theorem of Oracle fidelity, full interactions, or equivalence to an independent engine. | Same limitation. The inventory and the four independent-engine observations are empirical checks, not proof coverage. |

## Lean axiom sample

The 2026-12-29 audit queried `#print axioms` on 28 selected Lean theorems
in these groups, including `Mtg.Loop.certified_jump` and
`Mtg.Loop.draw_needs_mandatory_certificate`. The two life theorems and
`Mtg.Play.ManaCost.exactPayment` reported no axioms. The other selected
theorems depended only on subsets of `propext`, `Quot.sound` and
`Classical.choice`; none reported `sorryAx`. This is not an audit of every
declaration. Counts of Lean declarations and Verus items are not comparable
coverage metrics. To inspect the shortcut contract on the pinned Lean tree:

```sh
printf '%s\n' 'import Mtg' '#print Mtg.Loop.Certificate' \
  '#print axioms Mtg.Loop.certified_jump' \
  '#print axioms Mtg.Loop.draw_needs_mandatory_certificate' |
  lake env lean --stdin
```

Neither implementation claims general Magic legality. The M4 certificates
are scoped to v4 transitions; v6 combat does not extend them. The registered
card catalog is not a rules-text interpreter and does not treat unsupported
cards or unclassified abilities as successful no-ops.
