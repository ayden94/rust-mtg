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

## Remaining implementation backlog (not covered by the checks above)

Use the [per-clause probes](rules/AUDIT.md) to refine these items. `audit`
is the v1–v7 baseline. Look for the **separate** `v8` anchor, run its
suite and compare actual execution before deciding a gap is still open.

- [ ] External mode choosers, retargeting, grouped distributions, exotic
  costs, card-specific permission effects and irreversible rollback.
- [ ] Extend characteristic formulas; linked, reflexive, targeted delayed
  and simultaneous one-shot trigger programs.
- [ ] Simultaneous entrants with replacements, competing shared shields
  with redirect chains, prevention riders and arbitrary durations.
- [ ] Non-permanent attachment hosts, protection exceptions, battle
  protectors, split layouts, merged objects and nonmana turn-up.
- [ ] Declaration costs, multi-block permissions, trample over planeswalkers
  and restrictions outside the typed declaration descriptors.
- [ ] Extend reusable keyword programs and state-based checks from the
  remaining 701/702 families. A keyword name alone supplies no behavior.
- [ ] Extend recurrence certificates beyond exact and fixed-credit cases:
  multiple drivers, nested shortcuts and wider mandatory-loop witnesses.
- [ ] Unequal influence ranges, Emperor, shared team turns, Grand Melee,
  continuous variant stacks and draft procedures.
- [ ] Broaden machine-checked refinement of typed adapters, layer
  dependencies, event ordering, replay and serialization. Keep input facts,
  human choices, randomness and unmodeled rules explicit.
