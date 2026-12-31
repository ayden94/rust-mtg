# What Verus proves about v8 rulings

A proof covers a specific operation with stated inputs. For example, after
[playing a land](README.md#play-a-land-and-use-it), `zones::destination`
decides when the object needs a new ID. It does not prove that all IDs in
the imported snapshot were unique.

The `judge*.rs` modules below run inside the Verus target. The Rust protocol
adapter parses requests, chooses which kernel to call, schedules events and
serializes responses. Those steps are outside the proofs.

## Contract map

Read the guarantee and its limit together. A module named `X` lives in
`src/judge_X.rs`, except `core` ([`src/judge.rs`](../src/judge.rs)). To trace
a specific clause to its code and tests, [inspect its v8 record](../rules/README.md#inspect-an-entry).

[State, payments and turn order](#state-payments-and-turn-order) · [Characteristics, effects and combat](#characteristics-effects-and-combat) · [Setup, visibility and variants](#setup-visibility-and-variants) · [Repetition](#repetition)

### State, payments and turn order

| Kernel | Guarantee checked by Verus | Outside the proof |
| --- | --- | --- |
| core: `finish` | A rejected stage returns the input state, original failure and an empty event suffix. Success returns the supplied staged state and events. | Does not establish that an `Ok` from the engine is a legal game action. Retained mana is a separate replay. |
| core: `pass`, `play_land`, `reversal` | Valid live-seat masks determine handoff, resolution or advance. Check active main, stack and allowance for a land. Select restore, retain or unavailable from reversal facts. | Provenance of priority history, permissions, activated mana and hidden changes. |
| casting: `generic`, `debit`, `allocate_share` | Bound the selected generic cost after additions, reduction and minimum; exact fixed-lane payment, life affordability, conservation; positive division bounded by the remaining share. | Modal choice, targeting, eligibility, tax and nonmana costs are assembled by Rust. Life loss can be replaced. |
| zones: `destination` | For the modeled movement, preserve the physical ID, decide owner redirection and when a new object ID is required. | Source classification, uniqueness of the imported board and all special carry-over rules. |
| settle: `creature_fate`, `cancel_pairs` | Distinguish zero toughness, lethal damage, deathtouch and survival; cancel equal opposite counters without changing the difference. | Whole simultaneous batches, death-trigger contexts, choice order, general termination. |
| turns: `excess`, `next_turn` | Minimal discard count and checked turn increment. | Sequence of skips, extra turns, cleanup and automatic actions. |
| modes | Choice counts, occurrence limits, disjoint player/object keys, group uniqueness and eligibility predicate. | How text produces the choices, groups and permissions. |
| casting: `exact_division`, `entire_group` | Positive shares sum to the declared amount; accepted slices are in bounds with equal end IDs and distinct neighboring IDs. | Rust validates monotone group IDs and binds effects to slots. |
| casting: `cast_access`, `matches_parity` | Visibility and a grant are necessary, prohibition wins; parity of base plus X without overflow. | Rust evaluates live sources, zones, conditions and printed card facts. |
| mode19 | Prefer an eligible local chooser, with ordered fallback given the opponent and range facts. | Rust derives the facts and enumerates feasible choices. |
| retarget19 | Changed-slot counts, cardinalities and candidate thresholds. | Final-set legality, stack identity and replacement of the target vector. |
| cost19 | Accepted payment schedules are injective, in range and library-last; mill affordability. | Object selection, payment execution and reconstruction of retained actions. |

### Characteristics, effects and combat

| Kernel | Guarantee checked by Verus | Outside the proof |
| --- | --- | --- |
| layers: `first_eligible` | Earliest eligible candidate in the supplied order. | Timestamps, characteristic evaluation, dependency derivation, source validity and cycle detection. |
| changes: `remaining` | Bounded subtraction for prevention and removed counters. | Replacement selection, event composition, lifelink grouping and timing. |
| effects: `allows_target`, `permanent_target`, `fight_damage` | Shroud always prevents targeting and ordinary hexproof prevents opponent targeting for supplied flags. Check permanent types; compute nonnegative power or double self-fight amount. | Rust supplies opponent status, evaluates the source, handles qualified hexproof and checks other restrictions. |
| combat: `lethal_needed`, `strike_eligible` | Remaining lethal assignment and damage-step eligibility under the specified inputs. | Attack and block legality, defender history, evaluated creature set and simultaneous damage pipeline. |
| faces: `turn_up` | Correct permission conjunction; success updates orientation and timestamp, failure preserves both. | Face-up eligibility, costs and the projection of control. |
| keywords: `inverse_of` | Check supplied order and inverse relationships. | Fair shuffling, secrecy and correctness of search instructions. |
| mechanics: `least_toughness`, `proliferate_delta`, `adapt_delta` | An attained least toughness, and proposed additions for specified counters. | Which permanents participate, choices and subsequent replacements. |
| random: `wins`, `result_of`, `lowest` | Call matching, die range and modified arithmetic, attained minimum. | Distribution, recording and event selection. |
| formulas20 | A nonempty selection returns a member at least as large as every other stat. Only the empty selection has no maximum. | The adapter selects objects and evaluates layer dependencies. |
| trigger20 | Multiplicity of the supplied death batch and matching a linked source and slot. | Creation of triggers, APNAP order, targets and last-known information. |
| effects20 | A bounded sum of damage packets covers exactly the same possible shares up to the shield balance. | Rust orders competing effects, applies shields and dispatches riders. |
| definitions | Checked characteristic arithmetic and copying exceptions for joint stats. | Characteristic descriptors, layer selection and object enumeration. |
| triggers | Enqueue/retain decision for a delayed trigger. | Event collection, controller and condition facts. |
| entry | Earliest applicable class among represented replacements. | Admission, eligibility, ordering within a class and simultaneous cases. |
| shields | Allocation and balance consumption. | Assignment of competing events and remaining replacement vocabulary. |
| defenders | Required attacker and blocker group predicates. | Candidate generation and bounded declaration search. |
| [combat24](combat24.md) | Block capacity, first eligible edge, capped assignment credit and payment arithmetic. | Controllers supply declarations and damage packets. The Rust adapter builds the search space, checks restrictions, applies costs and reconstructs former defenders. |
| [loop25](loop25.md) | Period equality, counts, first unanswered seat, replacement at an owned decision and unanimous mandatory draw predicates. | Rust replays the commands, records decision ownership, checks private disclosures and admits the restricted mandatory program. |
| [seats26](seats26.md), [teams26](teams26.md) | Reach, marker counts, spacing and removal deficit; primary player and cyclic team succession. | Admission, roster and marker data, combat integration, ownership of choices and trigger ordering. |
| [formats26](formats26.md) | Draft rotation and command-zone predicates described in the profile. | Private cards and picks, command effects, generated abilities and actual stack and zone transitions. |
| objects21 | Half selection, host identity, ordered new IDs and successor matching. | Characteristic derivation and related-card event delivery. |
| link21 | Host, protection exception, protector and zero-defense predicates. | Attachment history, layering and actual battle trigger scheduling. |
| turnup21 | A special payment preserves its source; per-stat copy selection. | Ability filtering, payment order and replay use the shared Rust paths. |
| stage22: `take_ability` | The supplied slot and source match and removal preserves the exact ordered suffix and prefix. A mismatch leaves the whole vector unchanged. | Rust obtains the nonspell source ID. Slots denote positions at execution, not permanent handles. |
| [battle23](battle23.md), [active23](active23.md) | Band eligibility, rampage arithmetic, firebending conservation, power sums, counters and story acquisition. | Declarations, payments, source histories and turn timing. |
| [price23](price23.md), [origin23](origin23.md) | Alternative cost exclusion and payment arithmetic, access timing, time counters and Harmonize reduction. | Choice order, rollback of concrete objects, reuse of permission and entry transitions. |
| [cast23](cast23.md), [counter23](counter23.md) | Payment counts, history and loss predicates, chapter crossings and counter arithmetic. | Discovery of eligible spells, event batches, payload construction and resolving copies. |
| [traits23](traits23.md), [links23](links23.md) | Absorb and power-up arithmetic, blessing threshold, library remainder and pair eligibility. | Phasing, controller changes, secret choices and identity tracking across zones. |
| lib22, exchange22 | Checked mill-value addition, permitted land windows and simultaneous numeric swaps. | The adapter collects public successors and applies the chosen zone and replacement policy. |
| faces22, identity22 | Transformed status and commander routing predicates, count of spells exiled by Airbend. | The Rust adapter chooses physical card identities, resolves batch events and applies entry effects. |
| tokens22, status22 | Token creation count, supplied discard facts, eligible regeneration alternatives and remaining shields. | Source filters, APNAP decisions, substitutions and end-of-turn cleanup. |
| keywords, mechanics | Bounded search size, colored credit, eligibility for Blight payments, selection and Lesson ownership. | Search information, replacement application, identity and outside cards. |
| resource22, choices22 | Evidence shortfall, substitution limits, time counter eligibility and loyalty payment. | Which resources are available, payment order and the full choice transcript. |
| identity22, hidden22, stage22 | Meld eligibility, Airbend casting permission, Discover threshold, printed turn-up predicate and exclusive alternative costs. | Supplied identities, printed faces and permutations; the zone and stack adapters. |
| status22, variant22, exceptions22 | Signed adjustment, goad score, die light matching, poison recipient and controller ordering. | Combat search, room programs, random results and event scheduling. |
| attachments, faces | Link legality, reattachment timestamp and guarded transform epoch. | Restrictions, protection qualities and exact last-known projections. |
| actions | Life exchange arithmetic, control pair conditions and clash comparison. | Replacement interactions and mana-value projection. |

### Setup, visibility and variants

| Kernel | Guarantee checked by Verus | Outside the proof |
| --- | --- | --- |
| variants: `surviving_priority` | Cyclic selection of the first surviving seat from a declared start. | Removing players, control reversion and objects remaining in the game. |
| team: `pay_pair`, `change_life`, `settle` | One shared payment, bounded signed total and simultaneous team losses including the team poison threshold. | Typed resource projection, connections to individual effects and full team turns. |
| setup: `opening_counts`; construction: `count_with_limit` | Mulligan and bottom counts; bounded count and limit checks. | Legal card data, names, color identities, random sampling, tournament policy and the full pregame transcript. |
| view: `visibility` | Per-object permission decision on the supplied facts. | Viewer authentication, serialization and whole-response noninterference. |
| range | Cyclic distance and membership. | Frozen ring admission and operation-specific application. |
| formats | Roll price, payment conservation and scheme cleanup predicates. | Explicit command-deck order, observer and trigger facts. |

### Repetition

| Kernel | Guarantee checked by Verus | Outside the proof |
| --- | --- | --- |
| loop: `certify`, `earlier`, `forced` | Exact equality, interior checkpoints and strict earlier ordering. A mandatory cycle can authorize a draw only on equal encodings and both declines; induction assumes a replay law. | Encoding faithfulness, derivation of the replay law, trigger provenance and intervention decisions. See [shortcut scope](shortcuts.md#exact-cycles). |
| growth | Guarded reserve growth and checkpoint bounds. | Rust validates the narrow program shape and the witness replay. |

## Reproduce

Run from the repository root with the [pinned tools](../README.md#verify-the-engine).
The offline commands require cached dependencies. The rule text, a card
database and Lean are not required.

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

### What the regression tests establish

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
regression evidence, not independent proof. See [the baseline](history/m65-proofs.md)
and [the clause audit](../rules/README.md).
