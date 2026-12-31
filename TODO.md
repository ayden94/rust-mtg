# Rust adjudicator delivery plan

**Through M26.** The [ability ledger](rules/abilities702.tsv) records
tested CR 702 interactions. The [action ledger](rules/actions701.tsv) separates
working procedures from residual restrictions for each action. Use the
[M18 execution baseline](rules/README.md#m18-execution-baseline) to find
existing cases before adding new ones. An unconfirmed clause is a question
to investigate, not a known implementation gap.

## Roadmap: M18–M28

Apply the [release gates](#release-gates) to each extension. Run M27 and M28
alongside M19–M26. The [delivery record](#integrated-delivery-slices) below
shows which cases already have implementations and regression tests.

### Coverage baseline

- [x] **M18 — Reassess CR coverage (highest).** At `ce3ad64`, 223 of 2,652
  actionable clauses have a partial v8 witness, two have an explicit stop
  for the tested case and 2,427 remain unconfirmed. No clause received full
  credit. See the [grading criteria](rules/AUDIT.md#m18-execution-evidence)
  and [chapter counts](rules/README.md#m18-execution-baseline).

### Rule implementation

- [x] **M19 — Casting and illegal actions (highest).** Added scoped casting
  permissions, opponent mode selection, retargeting, grouped distributions
  and selected tap, sacrifice, exile and mill costs. [Payment reversal](docs/decisions.md#paying-selected-costs-and-reversing-an-illegal-play)
  retains completed mill batches. Arbitrary card-text permissions, external
  special-cost search and general shuffle or reveal reversal stay outside
  these contracts.
- [x] **M20 — Interacting effects and triggers (highest).** Added layer-aware
  characteristic reads, targeted and linked triggers, reflexive sacrifices
  and one-shot death choices. [Event programs](docs/events.md) cover
  simultaneous token entry, competing redirects and shared prevention with
  riders and durations. General simultaneous entry and arbitrary linked
  abilities are not implied.
- [x] **M21 — Special objects (high).** [Object transitions](docs/objects.md)
  cover copy exceptions, player and graveyard hosts, scoped protection,
  battle protectors, ordinary split spells, mutating merges and fixed nonmana
  turn-up costs. Fused spells, face-down piles, the Siege's last-counter
  cast and arbitrary copy or protection text are outside those contracts.
- [x] **M22 — Keyword actions (high).** Each of the 71 CR 701 actions has
  a reusable execution path and a positive CLI witness. The two slices
  below cover typed exceptions and state checks. The ledger identifies
  remaining restrictions, not a claim of exhaustive subclause coverage.
  - [x] **M22a — Heading witnesses.** Match 71 actions to applied CLI
    cases and index all 233 lettered clauses. Run the [action gate](docs/actions.md).
  - [x] **M22b — Exceptions and interactions.** Added library batches,
    exchanges, payments, token and discard replacements, regeneration,
    phase-specific events, face changes and variant actions. See
    [the input examples](docs/actions.md) for supported combinations.
- [x] **M23 — Keyword abilities (high).** Each of the 195 headings has an
  executable profile and an observed CLI witness. The tests include mixed
  interactions and state-based actions, not every pair of abilities or
  every subclause. See the ledger for the restrictions on each profile.
  - [x] **M23a — Existing profiles and targeting.** Check the first 25
    [ability profiles](docs/abilities.md) against actual CLI outcomes.
    Extend player and qualified targeting and test strike and evasion
    interactions.
  - [x] **M23b — Shared transitions.** Connect 170 more profiles to cost,
    activation, trigger, movement, combat, and layer processing. Exercise
    combined costs, multiple trigger payloads, reentry, phasing, copying
    and hidden views. Verify the selected [execution kernels](docs/verification.md).
- [x] **M24 — Combat (high).** Check [declaration costs and restrictions](docs/combat24.md),
  multi-attacker blocks, simultaneous damage, planeswalker trample and
  defending seats for battles. Arbitrary taxes and the transformed-cast
  trigger of a defeated Siege are outside this slice.
- [x] **M25 — Loops and shortcuts (high).** Replay [nested periods](docs/loop25.md)
  with multiple drivers, stop at an action or choice, and require every
  live player's response for a witnessed mandatory period. No draw follows
  from a timeout, an unobserved choice or a merely similar visible board.
- [x] **M26 — Multiplayer and variants (medium).** Add [unequal influence,
  Emperor and Grand Melee](docs/seats26.md), [shared team turns](docs/teams26.md),
  [command-zone effects and draft procedures](docs/formats26.md).
  Unsupported profile combinations and limits on concurrent turns are
  explicit. This is not a general multiplayer rules interpreter.

### Verification across milestones

- [ ] **M27 — Generated interaction tests (high).** Generate combinations
  of rules at scale and compare rulings against an independent reference
  where available. Save reproducible inputs and minimized counterexamples
  as regression cases.
- [ ] **M28 — Formal verification of execution paths (highest).** Prove
  that typed adapters and state transitions implement their specifications,
  including layer dependencies, event ordering, replay and serialization.
  Record which input facts, human choices, randomness and unmodeled rules
  remain outside the proofs.

## Release gates

- A supported ruling identifies the original state, requested action, any
  explicit choices, committed events, resulting state and applicable CR IDs.
  Do not encode a named card pair as a ruling.
- Do not turn a malformed request, unavailable rule, missing choice,
  unresolved recurrence or exhausted budget into a game loss or illegal play.
  Never commit a partial transition on rejection.
- For each extension: identify the rule and its exceptions, implement it on
  the shared path, add positive and adversarial scenarios, check the actual
  CLI and record the exact verified contract and remaining assumptions.
- Preserve v1–v7 on the original 204 inputs. Run [the local checks](docs/verification.md#reproduce):
  strict Clippy, formatting, tests, release build and
  `cargo verus focus --locked -- --no-cheating`.
  No new axioms, proof bypasses or silent fallbacks.
- Keep `rules/coverage.json` and the per-clause review evidence synchronized.
  Work left outside the model must be visible with a specific reason.
  Do not mark a family implemented because one example or lemma succeeds.
- When adding or changing a v8 case, review its [test mapping](rules/m18.tsv)
  and run `cargo run --locked --example cr_baseline -- --summary`. Keep the
  historical v1–v7 findings separate.

## Integrated delivery slices

A checked milestone records the cases listed here, not an entire CR family.
Use the [v8 API](docs/README.md) and [contract map](docs/verification.md)
for the behavior and limits of each operation.

- [x] **M6.5 — Reference release.** Rust [`281aa3e`](docs/history/m65-proofs.md)
  is the v1–v7 baseline. Lean `13ba7bb` is a historical reference.
- [x] **M7 — Rule inventory.** Pinned the 2026-11-06 edition and mapped
  3,183 clauses to areas. Reviewed 181 first and then 3,002 more, keeping
  citations separate from execution prerequisites. The [chapter table](rules/README.md#historical-evidence-ledger-first-181-entries)
  shows the original queue. Use `--cr-inventory --summary` for the complete
  baseline under `audit`.
- [x] **M8 — Shared rulings.** Added explicit simultaneous decisions (101.4),
  priority (117), identity and private-zone routing (400.3, 400.7), and
  transactional state preservation. Distinguished cancellation from an
  unmodeled reversal (734).
- [x] **M9 — Casting and payments.** Connected modes, grouped targets,
  distribution, permissions, cost locking, the mana window, payment and
  finalization (118, 601, 602, 605). Tested failure after a reversible mana action.
- [x] **M10 — Characteristics.** Evaluated the supplied formulas across zones,
  copy values and exceptions, dependencies, timestamps and cycles. Rechecked
  target eligibility after changes (604, 611–613).
- [x] **M11 — Replacement and prevention.** Rechecked proposed events after
  affected-player choices and barred repeated application (614–616). Covered
  single entries, persistent damage shields and their expiration.
- [x] **M12 — Resolution.** Combined last-known information, simultaneous state
  checks, delayed and intervening-if triggers, and active-player-first ordering
  before priority (603, 608, 704). Tested casting, layers, damage and zone
  changes in the same state.
- [x] **M13 — Objects.** Modeled permanent spells, typed characteristics,
  moves and redirection, copies, morph, tokens and private views. Covered
  permanent-only attachments, equip target restrictions, typed protection
  and transformation history.
- [x] **M14 — Turns and combat.** Handled extra or skipped steps, combat
  restrictions and requirements, assignment, damage and departure, including
  attacks on planeswalkers that left combat.
- [x] **M15 — Actions and shortcuts.** Added reusable exchange, library and
  counter operations from selected 701–702 families, recorded random outcomes,
  exact loops and guarded mana growth with an interior intervention point.
- [x] **M16 — Multiplayer.** Covered individual and allied seats, Commander,
  influence rings, Two-Headed Giant resource checks, Planechase die decisions
  and Archenemy scheme transitions.
- [x] **M17 — Integration review.** Ran end-to-end rulings and legacy comparisons,
  reproduced and fixed blockers found in independent review, and documented
  the remaining limits.
