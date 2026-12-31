# Reading the Comprehensive Rules inventory

Start with a rule number from a ruling. The inventory shows what the engine
can justify for that clause under the 2026-11-06 edition. It does not decide
whether an action is legal. Run the commands from the repository root.

## Inspect an entry

```sh
cargo run --locked -- --cr-inventory 400.3
```

For CR `400.3`, look at `entries[0]`. Two fields describe different paths:

- `audit.disposition` is `unsupported`. The v2 scenario rejected a private
  destination that did not belong to the owner.
- `v8.scope` describes redirection on the integrated path. Follow the
  [zone code](../src/protocol/game/zones.rs), [regression cases](../tests/judge_zones.rs)
  and [destination kernel](../src/judge_zones.rs). The `v8.limit` field
  excludes some identity exceptions and attachment choices.

A missing `v8` field means no curated link. Check the implementation before
concluding that the rule is missing. See the [proof boundaries](../docs/verification.md)
for the difference between a regression and a kernel guarantee.

## Which count answers your question?

For CR 701 use the [action ledger](actions701.tsv) and its
[executable check](../docs/actions.md). It tracks observed operations by
heading and records the limits on lettered clauses. It does not promote
historical audit rows, count an example as a proof, or amend the pinned
M18 snapshot.

For CR 702, the [ability ledger](abilities702.tsv) ties each listed
profile to [observed events and rejection reasons](../docs/abilities.md).
Unlisted abilities have not yet passed this check.

| Question | JSON field | Scope |
| --- | --- | --- |
| How many clauses are in this edition? | `total.clauses` | 3,183 numbered clauses, not headings. |
| Which clauses were outside the first review? | `total.unassessed` and entry `status` | 181 reviewed. The other 3,002 retain the historical label `unassessed`. |
| What did the v1–v7 audit find? | `audit.total` and entry `audit` | All 3,183 reviewed against Rust M6.5 (`281aa3e`). |
| Where is there a v8 implementation to inspect? | `audit.v8_anchors` and entry `v8` | 196 [evidence links](v8.json), each with a scope and limit. |

These populations overlap. Do not add the counts or divide the v8 anchors
by the clause total to estimate coverage.

## M18 execution baseline

At `main` commit `ce3ad64b05dc7cf8b4619930b93fc9af97f3d275`, **223 of
2,652 actionable clauses (8.41%)** have at least one reviewed v8 behavior
demonstrated by a passing CLI case. This measures documented test evidence,
not how much of the game the engine implements. No clause has an exhaustive
case and exception review, so none receives full credit.

The denominator excludes 483 definitions or references and 48 external
procedures from the 3,183 numbered clauses. The [grading criteria](AUDIT.md#m18-execution-evidence)
distinguish a specific unsupported request from a clause with no reviewed test.

| Chapter | Actionable | Partial | Unsupported case | Unconfirmed | Reference | External |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 · Concepts | 457 | 28 | 1 | 428 | 40 | 9 |
| 2 · Card parts | 85 | 2 | 0 | 83 | 18 | 17 |
| 3 · Card types | 148 | 6 | 0 | 142 | 16 | 0 |
| 4 · Zones | 70 | 7 | 0 | 63 | 6 | 2 |
| 5 · Turn structure | 144 | 16 | 0 | 128 | 6 | 0 |
| 6 · Spells, abilities and effects | 303 | 41 | 0 | 262 | 16 | 0 |
| 7 · Additional rules | 1,175 | 84 | 1 | 1,090 | 355 | 13 |
| 8 · Multiplayer | 156 | 21 | 0 | 135 | 9 | 6 |
| 9 · Variants | 114 | 18 | 0 | 96 | 17 | 1 |
| **Total** | **2,652** | **223** | **2** | **2,427** | **483** | **48** |

The [case ledger](m18.tsv) links 139 distinct tests to all 196 v8 anchors
and 31 additional clauses. Two anchors are context only: `615.2` is a
cross-reference and `705.1` concerns physical fairness. That leaves 194
anchored behaviors plus 29 additional partial cases. The other two cases
stop explicitly: creating a Treasure (`111.10a`) and using a planar die
in the numeric roll instruction (`706.7`). The latter does not rule out
the separate [Planechase procedure](../docs/multiplayer.md#planechase-and-archenemy).

Of the 223 partial cases, 130 had an `unsupported` finding in the old
audit, including `400.3`. Conversely, 703 old `partial` findings have no
reviewed v8 witness here. Neither difference measures gains or regressions:
the old audit reviewed source, while this report requires an executed case.

### Reproduce the counts

Run from the Rust root. Both commands execute the `judge_*` integration
suites. The second includes one row per clause in source order.

```sh
cargo run --locked --example cr_baseline -- --summary
cargo run --locked --example cr_baseline
```

`reviewed_commit` identifies the source reviewed for this snapshot. The
command tests the **working tree**, not a checkout of that commit. To compare
later work, keep the test harness and ledger available and inspect changes
to `src/`, the rules and the mapped assertions before publishing new counts.
For a single clause, compare `historical` and `baseline_probe_or_finding`
with `grade` and `witness.scope`. A historical probe is not a claim that
the current test exercises every part of that probe.

## Rust M6.5 audit

The audit combines the initial 181 assessments with 3,002
[individual findings and suggested probes](AUDIT.md). Every clause
has one disposition, with no inherited results or catch-all fallback.
Missing, reordered or duplicate records fail before a report is emitted.
The review is static and scoped to v1–v7. A proposed probe isn't a passing
regression. No disposition establishes full rule fidelity.

| Baseline disposition | Clauses |
| --- | ---: |
| Some implementation, with limits | 796 |
| Missing required behavior | 1,856 |
| Exposition or definition, no separate transition | 483 |
| Outside the adjudicator | 48 |
| **Total** | **3,183** |

`--cr-inventory 400.7a` illustrates the split: there is no original
evidence row (`status: unassessed`), yet `audit.disposition: unsupported`
records the missing carry-over rule. Use the exact `audit.module`,
`audit.finding` and, for new rows, `audit.probe` to plan implementation.
This table deliberately does not regrade the old engine based on v8.

## Query options

```sh
cargo run --locked -- --cr-inventory --summary
cargo run --locked -- --cr-inventory --areas
cargo run --locked -- --cr-inventory --area casting
cargo run --locked -- --cr-inventory --priorities
cargo run --locked -- --cr-inventory --v8
cargo run --locked -- --cr-inventory 601.2f
cargo run --locked -- --cr-inventory 400.7
cargo run --locked -- --cr-inventory 400.7a
cargo run --locked -- --cr-inventory 704.5aa
cargo run --locked -- --cr-inventory
```

The inventory is read-only. It needs neither the rule text nor a Lean
installation. All modes return JSON with the edition, global totals and
chapter totals. The last command includes every entry in source order.
An exact ID selects one entry **without changing the denominator**.
`--summary` omits entries. `--areas` gives counts by area name;
`--area NAME` selects its entries. `--priorities` returns three rankings.
`--v8` filters to entries with curated evidence.
Unknown IDs, unknown areas and extra arguments fail with nonzero exit
status and no partial JSON.

### Other baseline examples

* `400.7` is partial. The ordinary move kernel assigns a new identity;
  the proof does not cover every exception.
* `400.7a` has no original proof grade and the static audit records the
  missing exception. An exception never inherits the parent grade.
  `400.7e` has separate scenario evidence for a specific death trigger.
* `704.5aa` is unsupported: the v4 state-based action model has no speed resource.
* `733.4` is partial with conditional evidence. The decision kernel
  constrains draws, but it receives a classification and a projection
  of possible interventions. A timeout still does not mean a draw.

## Baseline and denominator

The [official text](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
effective **2026-11-06** is pinned, not fetched at build time. The tracked
[index](cr-20261106.tsv) holds just one-based source line and ID,
separated by a tab. No rule text, glossary, examples, credits, card data
or repeated table of contents are distributed. Numeric labels lose their
terminal punctuation. Letter suffixes, including `aa`, are retained.

The input is 985,613 bytes, UTF-8 with BOM and CRLF. SHA-256:
`524f5195a1e5f54bb13c735edf399ac717a4458e2713f398d1a3e6877186b829`.
Verify an unmodified local copy from the repository root:

```sh
bash tools/check-cr.sh < "$CR_TXT"
```

The script checks the digest, then independently extracts the numbered
body between the second chapter-one heading and the glossary. It compares
every ID and line to the index. It also runs the
[Rust reference extractor](../examples/cr_references.rs) and compares the
directed edges with [the checked-in graph](references.tsv).
No output and exit zero mean agreement.
Changing edition requires reviewing reordered, added, removed **and
semantically changed** rules before carrying forward any assessment.

Of 3,340 identifiers, 9 chapter and 148 section headings are navigational.
The denominator is **3,183 numbered clauses**: 1,182 numeric entries plus
2,001 lettered entries. Parents and their children count independently.
Some numeric clauses introduce a list or keyword. The counts do not
weight difficulty, independent obligations, gameplay frequency or reach.

## Historical evidence ledger (first 181 entries)

| Chapter | Clauses | Partial | Unsupported | Unassessed |
| --- | ---: | ---: | ---: | ---: |
| 1 · Concepts | 506 | 29 | 0 | 477 |
| 2 · Card parts | 120 | 0 | 0 | 120 |
| 3 · Card types | 164 | 2 | 0 | 162 |
| 4 · Zones | 78 | 7 | 1 | 70 |
| 5 · Turn structure | 150 | 22 | 0 | 128 |
| 6 · Spells, abilities and effects | 319 | 36 | 17 | 266 |
| 7 · Additional rules | 1,543 | 32 | 33 | 1,478 |
| 8 · Multiplayer | 171 | 1 | 0 | 170 |
| 9 · Variants | 132 | 0 | 1 | 131 |
| **All** | **3,183** | **129** | **52** | **3,002** |

The first 121
covered traces, verified kernels and known gaps. The next 60 complete
the individual reviews of 601 (10 partial, 17 unsupported), 704
(14 partial, 26 unsupported) and 734 (both unsupported), plus related
timing, additional cost and combat checks. An unassessed entry here can still have a complete baseline audit.
No clause in this ledger is marked fully implemented. The [M6.5 ledger](../docs/history/m65-proofs.md)
compares a different population: 81 Lean declarations, not CR clauses.

The [review data](coverage.json) assigns each reviewed ID once.
Groups share an anchor, scope and gap, not an implied range of rule IDs.
The 129 partial rows split into mutually exclusive evidence categories:

| Evidence | Count | Meaning |
| --- | ---: | --- |
| `kernel` | 32 | A named Verus contract establishes a property of the typed operation, not fidelity of the entire clause. |
| `conditional` | 7 | The stated property also relies on concrete callback, codec or decision inputs. |
| `scenario` | 76 | A related Rust test or scenario corpus exercises a limited behavior. This is not a proof or a claim that every subcase has a test. |
| `inspection` | 14 | A code path was identified; no test or proof credit is assigned here. |

The 52 `unsupported` entries name a missing behavior and the nearest
implementation boundary. A `test` path is a regression or fixture anchor,
not necessarily a dedicated per-rule assertion. The CLI reports curated
evidence, not the outcome of a new verifier run.

## How the first review assigned work

Every clause has exactly one [audit area](areas.json). The 55 areas
partition 413 families: 145 sections with ordinary numbered content and
268 numeric groups within 701 and 702. Section 600 has a heading but no
clauses. A family such as `702.2` includes its lettered children but not
`702.20`. The CLI rejects missing, overlapping and unused assignments.
Each area has a starting module and a reason for inspecting it. A module
may be the closest boundary for a **missing** feature.

| Review route | All clauses | Outside the first 181 |
| --- | ---: | ---: |
| `existingPath` · compare with a related operation | 1,437 | 1,258 |
| `modelExtension` · inspect the need for new state or actions | 1,302 | 1,302 |
| `reference` · setup, descriptions and terminology | 81 | 80 |
| `variant` · special formats, team rules and related mechanics | 363 | 362 |

These routes assign work, not credit. For example, loyalty and defense
can be stored as descriptors without implementing their game rules.
Classification never changes an entry's `status` or invents a `review`.

## Two different kinds of dependency

* `links.cites` and `links.citedBy` are source references. There are
  **1,348 distinct ordered pairs** from 902 clauses. The extractor reads
  explicit numeric references in rule paragraphs, not examples, the
  glossary, implicit concepts or titles. It excludes years and the three
  deck-size occurrences of 100 in 702.124b and 903.5a. It expands `601.2f–h`,
  `119.9–10` and `903.6–903.11` in index order at the named depth. It does
  not invent skipped letters or propagate section citations to children.
  References may be mutual, as with 601.2b and 601.2f.
* `links.requires` and `links.requiredBy` are [reviewed Rust execution
  relationships](prerequisites.json). A consumer uses the indicated
  prerequisite **on the stated path**, with a source anchor and reason.
  Both endpoints must have partial implementation evidence. These are
  56 direct relationships, not a complete call graph, an execution order,
  or a proof that every game uses the path. Only five ordered pairs occur
  in both graphs. Neither graph implies the other.

For example, `601.2f` cites `601.2b`. The v6 cost locker also needs the
additional and alternative cost choices (`118.8` and `118.9`). Conversely,
`601.2h` consumes that locked amount in v6. The v3 mana window (`601.2g`)
does not by itself supply v6 with a matching window.

## Interpreting historical priority rankings

`--priorities` gives at most ten clauses per list, omitting zero scores.
Ties follow source order. `mostCited` ranks distinct source clauses;
`mostRequired` ranks distinct reviewed consumers. `reviewNext` uses only
unassessed clauses and incoming citations. Headings are never candidates.
The following examples explain that ranking. For planned work, use the
[roadmap](../TODO.md#coverage-baseline), not the initial review queue.

1. **Unify casting and reversal.** The most cited clauses are 601.2b
   (59), 601.2f (54), 601.2h (52) and 601.2g (50). Test a proposal through
   target choice, cost locking, mana activation and payment. A failed
   proposal must not leak an object, payment or trigger. Rejection of
   one request is not reversal of earlier legal actions under 734.
2. **Share evaluated state across decisions.** In the reviewed paths
   613.1 has four consumers; 400.7 and 601.2h have three each. Test a
   characteristic change affecting target eligibility, followed by
   simultaneous deaths and lookup of the first graveyard identity.
3. **Extend regression evidence before expanding keywords.** Entries
   missing from the historical evidence ledger
   include 604.3 (11 citations), 700.2 (7) and 603.7d–g (6 each).
   Check characteristic-defining abilities, modes and delayed trigger
   ownership against the typed models before assigning support.

## Maintenance

```sh
cargo test --locked --test cr_inventory
cargo test --locked --test conformance scenario_rule_references -- --nocapture
cargo test --locked --all-targets
cargo verus focus --locked -- --no-cheating
```

The scenario check runs the Rust CLI over the structured conformance
requests and resolves `rules` arrays in responses, analyses and events.
It observed 87 distinct references in the initial run, including section
headings. A reference must resolve to a heading or a reviewed partial
clause. This catches stale IDs, not incorrect citations or wrong rulings.
It does not run a second engine or reinterpret the 204 historical matches.

For a new ruling, review the exact numbered clause and its exceptions,
link the owning Rust module and a reproducer, and name what remains outside
the claim. Split groups when the evidence differs. Keep unsupported and
unassessed separate. Rerun the audit and refresh this table. The inventory
is outside Verus and must never decide game outcomes.
