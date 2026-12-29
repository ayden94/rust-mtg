# What the Rust verifier checks on the integrated path

The [CLI](ADJUDICATION.md) is an executable adjudicator for typed scenarios,
not a proof of the entire Magic ruleset. Every `judge*.rs` module below
is inside the Verus target. The protocol module, including parsing, choice
and event construction, the scheduler and JSON serialization, is **outside**
Verus. A proof in the right column is about a kernel called on a real path,
not about every operation in the left column.

## Contract map

Files named `X` below are `src/judge_X.rs`, except `core` (`src/judge.rs`).
Use `--cr-inventory ID` for the exact clause's optional `v8` record, limit,
module and related regression suite. No record means no curated evidence
link, not a declaration that behavior is absent.

| Path / kernel | Mechanical guarantee | Outside that guarantee |
| --- | --- | --- |
| core: `finish` | A rejected stage returns the input state, original failure and an empty event suffix. Success returns the supplied staged state and events. | Does not establish that an `Ok` from the engine is a legal game action. Retained mana is a separate replay. |
| core: `pass`, `play_land`, `reversal` | Valid live-seat masks determine handoff, resolution or advance. Check active main, stack and allowance for a land. Select restore, retain or unavailable from reversal facts. | Provenance of priority history, permissions, activated mana and hidden changes. |
| casting: `generic`, `debit`, `allocate_share` | Bound the selected generic cost after additions, reduction and minimum; exact fixed-lane payment, life affordability, conservation; positive division bounded by the remaining share. | Modal choice, targeting, eligibility, tax and nonmana costs are assembled by Rust. Life loss can be replaced. |
| zones: `destination` | For the modeled movement, preserve the physical ID, decide owner redirection and when a new object ID is required. | Source classification, uniqueness of the imported board and all special carry-over rules. |
| layers: `first_eligible` | Earliest eligible candidate in the supplied order. | Timestamps, characteristic evaluation, dependency derivation, source validity and cycle detection. |
| changes: `remaining` | Bounded subtraction for prevention and removed counters. | Replacement selection, event composition, lifelink grouping and timing. |
| settle: `creature_fate`, `cancel_pairs` | Distinguish zero toughness, lethal damage, deathtouch and survival; cancel equal opposite counters without changing the difference. | Whole simultaneous batches, death-trigger contexts, choice order, general termination. |
| effects: `permanent_target`, `fight_damage` | Target predicate for supplied types, controllers and keywords; exact nonnegative power or double self-fight amount. | Derivation of the characteristics, other restrictions, any unrelated instructions. |
| turns: `excess`, `next_turn` | Minimal discard count and checked turn increment. | Sequence of skips, extra turns, cleanup and automatic actions. |
| combat: `lethal_needed`, `strike_eligible` | Remaining lethal assignment and damage-step eligibility under the specified inputs. | Attack and block legality, defender history, evaluated creature set and simultaneous damage pipeline. |
| variants: `surviving_priority` | Cyclic selection of the first surviving seat from a declared start. | Removing players, control reversion and objects remaining in the game. |
| team: `pay_pair`, `change_life`, `settle` | One shared payment, bounded signed total and simultaneous team losses including the team poison threshold. | Typed resource projection, connections to individual effects and full team turns. |
| setup: `opening_counts`; construction: `count_with_limit` | Mulligan and bottom counts; bounded count and limit checks. | Legal card data, names, color identities, random sampling, tournament policy and the full pregame transcript. |
| view: `visibility` | Per-object permission decision on the supplied facts. | Viewer authentication, serialization and whole-response noninterference. |
| faces: `turn_up` | Correct permission conjunction; success updates orientation and timestamp, failure preserves both. | Face-up eligibility, costs and the projection of control. |
| keywords: `inverse_of` | Check supplied order and inverse relationships. | Fair shuffling, secrecy and correctness of search instructions. |
| mechanics: `least_toughness`, `proliferate_delta`, `adapt_delta` | An attained least toughness, and proposed additions for specified counters. | Which permanents participate, choices and subsequent replacements. |
| random: `wins`, `result_of`, `lowest` | Call matching, die range and modified arithmetic, attained minimum. | Distribution, recording and event selection. |
| loop: `certify`, `earlier`, `forced` | Exact equality, interior checkpoints and strict earlier ordering. A mandatory cycle can authorize a draw only on equal encodings and both declines; induction assumes a replay law. | Encoding faithfulness, derivation of the replay law, trigger provenance and intervention decisions. See [shortcut scope](SHORTCUT.md). |

## Further integrated kernels

| Kernel | Mechanical guarantee | Remaining boundary |
| --- | --- | --- |
| modes | Choice counts, occurrence limits, disjoint player/object keys, group uniqueness and eligibility predicate. | How text produces the choices, groups and permissions. |
| definitions | Checked characteristic arithmetic and copying exceptions for joint stats. | Characteristic descriptors, layer selection and object enumeration. |
| triggers | Enqueue/retain decision for a delayed trigger. | Event collection, controller and condition facts. |
| entry | Earliest applicable class among represented replacements. | Admission, eligibility, ordering within a class and simultaneous cases. |
| shields | Allocation and balance consumption. | Assignment of competing events and remaining replacement vocabulary. |
| defenders | Required attacker and blocker group predicates. | Candidate generation and bounded declaration search. |
| attachments, faces | Link legality, reattachment timestamp and guarded transform epoch. | Restrictions, protection qualities and exact last-known projections. |
| actions | Life exchange arithmetic, control pair conditions and clash comparison. | Replacement interactions and mana-value projection. |
| growth | Guarded reserve growth and checkpoint bounds. | Rust validates the narrow program shape and the witness replay. |
| range | Cyclic distance and membership. | Frozen ring admission and operation-specific application. |
| formats | Roll price, payment conservation and scheme cleanup predicates. | Explicit command-deck order, observer and trigger facts. |

## Reproduce

Use the pinned tools in [README](README.md). There is no new runtime
dependency on the rule text, a card database or a Lean installation.

```sh
cargo fmt --all -- --check
rustfmt --edition 2021 --check src/protocol/cr.rs src/protocol/game.rs
cargo clippy --locked --offline --all-targets -- -D warnings
RUSTFLAGS='-D warnings' cargo verus focus --offline --locked -- --no-cheating
cargo test --locked --offline --all-targets
cargo build --release --locked --offline
target/release/rust-mtg < examples/integrated-combat.json
target/release/rust-mtg --cr-inventory --summary
target/release/rust-mtg --cr-inventory --v8
```

`tests/ruling/mod.rs` checks rule numbers in CLI response evidence against
the pinned index. This cannot establish that a valid number is the right
rule. `tests/judge_integration.rs` runs multiple actions without mutating
the state between scenario versions. `tests/judge_admission.rs` and the
module suites exercise counterexamples involving malformed commands,
impossible pass history, pre-priority losses, last-known control, simultaneous
life gain, entry counters, token observation and rollback.

`tests/judge_resolution.rs` checks the combination of distributed damage
and life-gain replacement, source departure within a resolving ability,
once-only target checking across keyword dispatch, and replay of an
initial legend choice followed by a payment decision. `tests/judge_loop.rs`
also rejects shortcuts relying on a favorable random outcome.
`tests/judge_timing.rs` distinguishes beginning-of-step events from the
turn draw, checks protection against a characteristic-defined spell color,
compares both seat orders of a life exchange, and exercises a win effect
with a surviving opponent outside the limited range of influence.

The old two live-Lean differential tests are opt-in. The local compatibility
run used the M6.5 Rust executable, not a rebuilt Lean binary. Treat it as
regression evidence, not independent proof. See [the baseline](M65-PROOFS.md)
and [the clause audit](M7-CR.md).
