# Lean reference contract

The baseline is `ayden94/lean-mtg` at
`13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2`. Milestone compatibility means
matching the documented subset, not adding support for all of Magic.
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

Raw Oracle/ruling exports, local inventory output, and upstream engine source
stay outside the Rust repository. Compare only supported shared scenarios,
and list all known renderer, number, resource, proof, and semantics gaps.
