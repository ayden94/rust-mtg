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
