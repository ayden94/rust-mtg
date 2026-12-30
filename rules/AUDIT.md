# Clause audit contract

Use this format when maintaining the v1–v7 baseline. For a ruling,
[look up the clause](README.md#inspect-an-entry) and check its separate v8
evidence. Runtime decisions must come from the game state and rules code,
never from an audit label.

## Record layout

For the 2026-11-06 edition, each numbered clause has exactly one baseline
source. `coverage.json` contains the 181 initial reviews, including scoped
proof or scenario evidence. The other 3,002 reviews use tab-separated
records under `audit/`, in source order within a file:

1. Exact CR identifier, including any suffix.
2. `partial`, `unsupported`, `reference` or `external`.
3. Nearest owning Rust module or the boundary that lacks the behavior.
4. Specific implementation finding or gap.
5. A probe or acceptance criterion. This is a test *idea*, not a pass.

## Dispositions

`partial` requires behavior on an actual path, but never means the whole
clause is satisfied. `unsupported` identifies a missing capability, not an
illegal action. `reference` covers terminology or exposition without a
separate transition; definitions may still constrain another operation.
`external` covers physical, organizational or social responsibility outside
the engine. These last two outcomes do not count as implemented.

## Preserve the baseline

The snapshot compares the original v1–v7 endpoints at `281aa3e`. New
adjudication paths need their own evidence and must not retroactively
upgrade a historical rating. A proof of a data-structure operation is not
a proof of the surrounding game rule. An unassessed entry in the historical
evidence ledger is not necessarily an unreviewed entry in the clause audit.

## M18 execution evidence

The [execution report](README.md#m18-execution-baseline) grades the exact
numbered clause, never its parent, siblings or chapter. Keep `reference`
and `external` outside the actionable denominator even if a related test
exists. Do not transfer `partial` or `unsupported` from the old audit.

| Grade | Evidence required |
| --- | --- |
| `full` | Review every obligation and exception, including choices and interactions, with passing positive and negative cases and no known gap in the declared domain. M18 never awards this from an example. |
| `partial` | A passing named test checks a specific effect, rule-based rejection, choice or outcome. Credit only the described behavior. |
| `unsupported` | The tested operation stops with the exact clause and an engine-generated reason. This is scoped to that request, not every path for the rule. |
| `unconfirmed` | No mapped execution establishes a result. This includes implemented behavior without a reviewed case. |

Each [TSV row](m18.tsv) contains space-separated exact IDs, Cargo test
target, test name, expected outcome and the assertion's scope. Begin with
the historical probe or finding and the `v8` scope and limit, if any.
Read the named test before adding an ID. For example, the `603.7b` case
checks a choice among simultaneous attackers, not simultaneous deaths.
A single scenario can exercise several clauses. Assign each ID only once.

The [runner](../examples/cr_baseline.rs) requires the suites to pass and
the named case to produce the recorded status at least once. The assertions
in the test establish the behavior; neither a status nor an event citation
alone establishes it. Review the mapping again if those assertions change.
The runner rejects missing anchors, duplicate IDs, headings, unknown IDs and
missing observations. An `unsupported:reason` row must match both the rule
and reason. Caller-injected `declaredUnsupportedEffect`, exhausted budgets
and malformed input cannot earn credit.
