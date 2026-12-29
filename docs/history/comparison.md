# Rust M6 and Lean M6: scenario agreement

The two CLIs agreed on 204 requests, from life changes to catalog lookup.
This comparison pairs Rust `03d3341` with `ayden94/lean-mtg` at
`13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2`. M6.5 retained the corpus
and [extended the arithmetic proofs](m65-proofs.md#boundaries).

## Comparison contract

Successful shared requests compare complete parsed JSON and exit status.
For rejected requests, compare the envelope, error code, and applicable
action index; explanatory prose is not a portable diagnostic contract.

| Milestone | Primary behavior to compare | Proof boundary to compare separately |
| --- | --- | --- |
| M0 / v1 | Isolated signed life transition and exact JSON integers | Target arithmetic and preservation of the other player; Lean's integers are not machine-bounded |
| M1 / v2 | Trusted structural snapshot, opaque descriptions, move/shuffle/replay/view | Fresh current identity, physical identity, structural preservation and shuffle permutation; view confidentiality is scoped |
| M2 / v3 | Explicit priority and casting choices, basic mana, exact costs, step/SBA fuel and resume | Turn and pass decisions, same-state loss tests, lane and total payment arithmetic; these are not full game legality |
| M3 / v4 | Typed programs, event proposals, replacements and prevention, activation costs, APNAP and scoped last-known information | Structural and reserve guards; sampled wire agreement alone proves no state invariant |
| M4 / v5 | Real replay, exact/additive recurrence, finite bounds, shortening, intervention and mandatory draw | Whole-state deterministic repetition and resource-shift law; arithmetic lemmas alone do not prove the executable replay |
| M5 / v6 | Bounded combat recipes, layers and faces, checked casting, departures and simultaneous damage | Identity preservation and payment necessity; no general combat correctness claim |
| M6 / v7 | Pinned Oracle identity lookup, explicit unsupported profiles, coverage inventory and selected independent-engine checks | No proof of Oracle fidelity, full card coverage, or cross-engine equivalence |

## M6 comparison — 2026-12-29

The [comparison commands](README.md#differential-checks) run both executables for each request.
The corpus contains inputs, not cached answers. Each row below matched
on the stated contract. Debug Rust ran all 204 cases. The optimized
binary used for [performance measurements](performance.md) was separately
checked on the 193 structured requests.

### Additional probes

Outside these counts, both measured binaries agreed on 15 successful
large-allocator requests. For the first move, cast choice, mana activation,
additive analysis and combat prefix in v2–v6 respectively, set `nextObjectId`
to each of 2^64, 2^80 and 2^128 without passing through floating point.
The v2 regression also reuses a returned snapshot across the u64 boundary.
These checks exercise the fallback, not a new Verus proof.

Two integration regressions are covered separately: the large-ID snapshot
round trip, and a v5 intervention that runs out of automatic or action
budget before reaching its checkpoint. The latter must return `suspended`
with the original budget reason, not `invalidResponse` or a draw. We also
compared 132 distinct shorter action prefixes derived from the v6 fixtures.
They overlap the stored cases and are not added to the corpus total.

### Results by protocol

| Input | Matches | Scope |
| --- | ---: | --- |
| v1 | 11 | Raw strings including duplicate keys, exponent spelling and overflow |
| v2 | 11 | [Movement, replay, visibility](validation.md#m1-objects-and-zones) |
| v3 | 20 | [Turn, priority, payment and suspension](validation.md#m2-turn-progression) |
| v4 | 70 | [Typed events, replacements, trigger ordering](validation.md#m3-combos) |
| v5 | 25 | [Loop classification, shortcut and intervention](validation.md#m4-loops) |
| v6 | 52 | [Combat, layers, spells and faces](validation.md#m5-combat-and-layers) |
| v7 | 15 | [Catalog and profile handoff](validation.md#m6-catalog-and-comparisons) |

These are sampled observations, not a proof of equivalence. The v2–v7
runner reserializes requests, so it cannot test duplicate keys or exact
lexical spellings. Whitespace, key order, and rejected-input `message`
text are not compared. Error codes, action indices and ordered event traces
are compared where present.

### Differences outside the corpus

- Rust rejects lone UTF-16 surrogate escapes rather than substituting U+FFFD.
- A scalar inside 126 arrays in an ignored top-level field succeeds in
  both engines. With 127 arrays Rust returns `invalid_json` and no state;
  the pinned Lean build still succeeds.
- Rust caps compact exponent expansion at 1,000,000 added decimal zeros.
  Arbitrary-precision fallbacks preserve large supported integer values
  but do not extend the machine-integer Verus proofs.

The [proof comparison](proof-comparison.md) separates tested behavior from
proved properties. Neither a full game, a full card implementation nor a
general loop adjudicator follows from these comparisons. Raw Oracle/ruling
exports, local inventory output and upstream engine source stay outside
the Rust repository.
