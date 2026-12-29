# M4 local validation

The baseline is Lean v5 at `13ba7bb`. The analysis runs the Rust v4 transition
on each proposed action, only allowing a priority-to-priority segment.
It checks the whole state for exact recurrence, or a whole-state additive
candidate plus the resource guard at every action. Unverified budgets and
failed guards never become draws.

The runner factors away excess mana and a positive singleton mark on an
indestructible creature while processing a priority action. When returning
the state it restores the reserves, except mana after an ended step and
damage on an object whose mark no longer exists. Shortcuts only use a
finite round count. Potential intervention is distinct from accepting a
finite proposal or explicitly declining intervention.

`cargo verus focus --offline --locked` reported 13 verified items and no
errors, and inherited v1–v3 Rust regression tests passed. The new verifier
claims are the executable bounded mana cap and the arithmetic law that
an affordable demand leaves the same core under an arbitrary natural
offset. The Rust v4 adapter and v5 evaluation orchestration are not
Verus-verified, and this is **not** the Lean full-state `certified_jump`
theorem. Large resource arithmetic still uses the unverified BigUint path.

Compared complete JSON results and exit status; diagnostic text alone was
excluded on errors. All 70 v4 requests still matched after introducing
reserve factoring. All 25 v5 requests matched, including:

- exact repetition, finite Druid bounds, action and automatic budgets;
- one million accepted additive rounds yielding 3,000,000 colorless mana;
- mandatory no-intervention draw, an opposed chain with pending
  intervention, explicit two-player decline, finite acceptance, and Seal
  of Cleansing as a different legal action at a reconstructed checkpoint;
- a growing non-indestructible damage mark that remains `unknown` without a
  certificate and can still be replayed finitely.

The live comparison runner uses arrays of `{"label": "...", "request": {...}}`
records. It ignores recorded response columns and invokes both executables.
On macOS, separate fixture paths with `:`:

```sh
LEAN_MTG_BIN=/path/to/pinned/mtg \
MTG_CONFORMANCE_FIXTURES=v5-exact-differential.json:v5-additive-differential.json:v5-guard-differential.json \
cargo test --offline --locked --test conformance -- --ignored
```

Use the v1 differential test for noncanonical number spellings and
duplicate object keys; the scenario runner consumes structured JSON.
