# Rust CR adjudicator — delivery plan

**Goal:** adjudicate the largest faithful subset of the pinned Comprehensive
Rules using shared Rust semantics, with Verus contracts on the executed
operations. The inventory, a proof count and a set of matching fixtures
are evidence, not the product. A milestone ending is not a stop condition.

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
- Preserve v1–v7 on the original 204 inputs. Run strict Clippy, formatting,
  tests, release build and `cargo verus focus --locked -- --no-cheating`.
  No new axioms, proof bypasses or silent fallbacks.
- Keep `rules/coverage.json` and the per-clause review evidence synchronized.
  Work left outside the model must be visible with a specific reason.
  Do not mark a family implemented because one example or lemma succeeds.

## Integrated delivery slices

Checked means the specific slice below has a runnable implementation and
associated regression evidence. It never closes a whole chapter. The
remaining work after these slices is listed separately. Start with
[the current adjudicator](ADJUDICATION.md) and [its contracts](VERIFICATION.md).

- [x] M6.5 — keep the Rust reference release `281aa3e` and its verified
  kernels. Lean `13ba7bb` is historical reference material only.
- [x] M7 — pin the 2026-11-06 rule index, map all 3,183 clauses to areas,
  separate citations from execution prerequisites and audit 181 clauses.
- [x] M7 — individually review the remaining 3,002 clauses against the
  Rust baseline. The numbers below are the starting queue, not coverage.
  `--cr-inventory --summary` reports the baseline under `audit`.
  - [x] 100s: 477 · concepts, resources, priority and actions
  - [x] 200s: 120 · card structure and characteristics
  - [x] 300s: 162 · types and type-specific rules
  - [x] 400s: 70 · zones, visibility and identity exceptions
  - [x] 500s: 128 · turn structure and combat
  - [x] 600s: 266 · stack, triggers, resolution and effects
  - [x] 700s: 1,478 · keyword actions, abilities and special mechanics
  - [x] 800s: 170 · multiplayer, range and teams
  - [x] 900s: 131 · variants
- [x] M8 — common ruling API, explicit decisions and transactional state.
  Test identity and private-destination routing (400.3, 400.7), simultaneous
  decisions (101.4), priority (117) and reversal boundaries (734). Prove
  state preservation and distinguish unmodeled reversal from cancellation.
- [x] M9 — casting, activation and payment (118, 601, 602, 605). Connect
  modes, target assignment, distribution, legality, cost lock, mana window,
  payment and finalization. Check a failure after a reversible mana action.
- [x] M10 — shared characteristic evaluation (604, 611–613). Check dependency
  order, timestamps, cycles, copy values and target eligibility after changes.
- [x] M11 — proposed events, replacement, prevention and affected-player
  decisions (614–616). Test re-evaluation and prohibit repeated application.
- [x] M12 — resolution, last-known information, simultaneous state checks,
  triggers and APNAP before priority (603, 608, 704). Exercise interactions
  across casting, layers, damage and zone changes in one state.
- [x] M13 — typed characteristics, permanent spells, ordinary moves and
  redirection, copies, morph, tokens and hidden views.
- [x] M14 — turn scheduler and combat: extra or skipped steps, restrictions,
  requirements, assignment, damage and departure.
- [x] M15 — selected actions and abilities (701–702) through reusable
  operations, deterministic random transcripts, exact loops and intervention.
- [x] M16 — individual multiplayer, allied seats, Commander and a separate
  Two-Headed Giant resource adjudicator.
- [x] M17 — run end-to-end rulings, legacy comparisons and independent
  review of the integrated subset. Reproduce and correct the reviewed
  blockers, and document the boundary instead of claiming completeness.

## Follow-through on the original gaps

- [x] Multiple modes, per-group target binding and typed permission checks.
- [x] All-zone characteristic definitions and copy exceptions for the
  supplied formulas; delayed and intervening-if trigger programs.
- [x] Single-entry replacements, persistent prevention and expiration.
- [x] Permanent-only attachments, equipped target restrictions, typed
  protection, transformation history and departed planeswalker defenders.
- [x] Additional reusable exchanges, library operations and counter actions.
- [x] Guarded mana growth with an interior checkpoint and intervention.
- [x] Influence rings, a Two-Headed Giant resource model, Planechase die
  decisions and Archenemy scheme transitions.

## Roadmap: M18–M28

Start with M18. The checked items through M17 cover specific cases, not
entire rule families. Apply the release gates above to each extension.
Run M27 and M28 alongside M19–M26 rather than waiting until M26 ends.

### Coverage baseline

- [ ] **M18 — Reassess CR coverage (highest).** Pin the `main` commit under
  review and define what counts as full, partial or unsupported behavior
  for each clause. Use the [per-clause probes](rules/AUDIT.md): `audit`
  describes v1–v7, not current coverage. Check the separate `v8` evidence
  against actual execution. Publish counts with a stated denominator and
  report definitions and out-of-model procedures separately.

### Rule implementation

- [ ] **M19 — Casting and illegal actions (highest).** Generalize casting
  permissions, external mode choices, retargeting, grouped distributions
  and unusual costs. Test reversal of illegal actions and identify which
  effects cannot be undone.
- [ ] **M20 — Interacting effects and triggers (highest).** Extend
  characteristic formulas and test layer dependencies with linked,
  reflexive, targeted delayed and simultaneous one-shot triggers. Cover
  simultaneous entrants, competing replacement and prevention effects,
  shared shields, redirection chains, prevention riders and durations.
- [ ] **M21 — Special objects (high).** Handle copy exceptions, attachments
  to non-permanents, protection exceptions, battle protectors, split cards,
  merged objects and nonmana costs to turn a permanent face up.
- [ ] **M22 — Keyword actions (high).** Implement every CR 701 action as a
  reusable operation, including its exceptions and state-based checks.
- [ ] **M23 — Keyword abilities (high).** Implement every CR 702 ability
  and test its interactions with other abilities and state-based actions.
  Recognizing a keyword name does not establish its behavior.
- [ ] **M24 — Combat (high).** Cover declaration costs, restrictions beyond
  the current descriptors, permission to block multiple attackers, trample
  over planeswalkers and combat involving battles.
- [ ] **M25 — Loops and shortcuts (high).** Extend recurrence certificates
  beyond exact and fixed-credit cases to multiple drivers, nested shortcuts
  and mandatory loops. Check where each participant can intervene.
- [ ] **M26 — Multiplayer and variants (medium).** Cover unequal influence
  ranges, Emperor, shared team turns, Grand Melee, continuous effects in
  variant stacks and draft procedures.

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
