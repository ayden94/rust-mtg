# rust-mtg

Rust + Verus adjudication engine for a growing subset of the Magic
Comprehensive Rules (CR). Rust is the development target; no Lean checkout
is needed to build, run the local suite or query the rule inventory.
See the [implementation plan and open work](TODO.md) for the progression
from rule coverage to executable, verified adjudication.

The historical comparison baseline is `ayden94/lean-mtg` at
`13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2` (M6). A milestone is not at parity
until both engines accept and reject corresponding fixtures and their claimed
proof properties and integer domains have been compared. That comparison
applies to v1–v7, not to the new integrated engine.

## Run the adjudicator

```sh
cargo run --locked --release < examples/integrated-combat.json
cargo run --locked --release < examples/entry-and-intervention.json
cargo run --locked -- --cr-inventory 400.3
cargo run --locked -- --cr-inventory --v8
```

The [v8 adjudicator](ADJUDICATION.md) carries a typed state through land
play, casting, stack resolution, combat and the next main phase. The first
example commits 19 commands and leaves the defender on 17 life. The second
rechecks a delayed trigger after a response and damage prevention. See the
[proof boundary](VERIFICATION.md) for what the kernels verify. This is a trusted
rules API, not a parser for arbitrary card text or an authenticated game
server. Use [the viewer projection](VIEW.md) before sharing hidden state.

## Historical scenario interfaces

The CLI supports isolated life effects (M0), object state
and moves (M1), game progression (M2), typed combo replay (M3), loop certificates
and shortcuts (M4), scoped combat and mechanics (M5), then the versioned
catalog and external comparisons (M6). No bulk card data is included.
These are distinct scenario contracts, not a complete game of Magic.

**M7** indexes the [2026-11-06 CR and the evidence for each reviewed
clause](M7-CR.md). Each clause has an audit area. Source citations and
reviewed runtime prerequisites are separate, bidirectional relationships.
Neither constitutes a proof. This does not change v1–v7 rulings.

```sh
cargo run --locked -- --cr-inventory --summary
cargo run --locked -- --cr-inventory --areas
cargo run --locked -- --cr-inventory --area casting
cargo run --locked -- --cr-inventory 601.2f
cargo run --locked -- --cr-inventory --priorities
```

**M6.5** extends verification of the existing runtime without introducing
a new protocol. See the [property ledger](M65-PROOFS.md) for the exact
scope and remaining assumptions, and [build and runtime costs](M65-COST.md)
for a comparison with M6. Historical [compatibility](COMPARISON.md),
[proof boundaries](PROOF-COMPARISON.md) and [measurements](PERFORMANCE.md)
refer to Rust M6. The M0 measurements below apply only to that prototype.

The v1 CLI sends representable life transitions through the Verus-checked
operation. For larger operands or overflowing results it uses verified
arbitrary-length signed limb arithmetic. The parser, serializer, and
conversion between `num-bigint` and the verified representation are
outside the proof.
The adapter bounds exponent expansion and does not promise verbatim
diagnostic messages from Lean. Compatibility remains under test.
Duplicate JSON object keys are rejected before any transition. A lone
UTF-16 surrogate escape is rejected rather than replaced by U+FFFD as in
Lean's JSON parser.
The Rust CLI also limits JSON nesting, even inside ignored fields. With a
top-level object and an extra field containing a scalar wrapped in arrays,
126 arrays succeed, while 127 return `invalid_json` (exit 1) without a
state or event. The pinned Lean CLI accepted both inputs. This intentional
resource limit applies before the transition, not to the life calculation.

With the pinned Verus binaries on `PATH`:

```sh
cargo verus focus --locked -- --no-cheating
cargo test --locked --all-targets
```

Optional historical differential checks require a separately supplied
reference executable:

```sh
export LEAN_MTG_BIN=/absolute/path/to/lean-mtg/.lake/build/bin/mtg
fixtures=$(printf '%s:' conformance/*.json)
MTG_CONFORMANCE_FIXTURES=${fixtures%:} \
  cargo test --locked --test v1 --test conformance -- --ignored
```

The last command compares exit codes and JSON on both binaries (11 raw
v1 requests and 193 structured requests covering v2–v7), including
exact integers that exceed `i64`. It ignores only the explanatory `message`
field on rejected inputs. The Rust adapter rejects compact exponent notation
that would add more than 1,000,000 decimal zeros. Such resource limits and
the unverified conversion layer remain differences from the Lean model.

## Comparison protocol

Measure optimized engine-only execution and CLI JSON replay separately, using
the same inputs. Measure clean build, warm rebuild, and Verus checking as
separate runs. Record toolchain install bytes, dependency caches, and build
outputs separately; never include Oracle exports or count them as build output.

### Bootstrap measurement: Apple M4 Pro

Verus `0.2026.12.06.d8ac11a` (official `arm64-macos` artifact) uses Rust
`1.100.1-aarch64-apple-darwin`. The isolated minimal Rust installation took
7.71 seconds and occupied 451 MiB (`RUSTUP_HOME`) plus 11 MiB (`CARGO_HOME`).
Unpacked Verus occupied 132 MiB. These are toolchain sizes, excluding the
download archive. The one-file life probe verified in 1.19 seconds; an
immediate verify-and-compile pass took 0.33 seconds and emitted a 28 KiB
library (allocated size). These interactive measurements are not M6
build timings and do not compare engine runtime.

The pinned Lean M6 checkout, built from a source archive with no `.lake`
directory, took 14.64 seconds clean and 0.15 seconds for an immediate unchanged
rerun of `lake build --wfail`. Its `.lake` occupied 278 MiB, including the
103 MiB `mtg` executable. The full Lean regression suite passed afterward.
These are individual lab measurements, not a comparison of matched workloads
against the Rust v1 implementation.

### M0 build comparison

Single runs on the same Mac, using the historical Lean M0 source (`e4f3378`)
and the Rust v1 CLI before duplicate-key validation. Each command started with its own empty build
directory, then ran unchanged again. The Rust dependency download cache was
already populated, and both Rust runs used `--offline --locked`.

| Command | Empty build dir | Immediate rerun | Build directory |
| --- | ---: | ---: | ---: |
| Lean `lake build --wfail` | 3.53 s | 0.14 s | 204 MiB |
| `cargo build` | 6.18 s | 0.03 s | 119 MiB |
| `cargo verus build` | 20.57 s | 17.45 s | 194 MiB |

In the measured rerun, `cargo verus build` ran the verifier again. None of
these figures is an engine execution benchmark, and the proof domains of
the two M0 implementations differ.

### M0 single-request CLI smoke benchmark

Using the historical Lean M0 executable and the optimized Rust executable
built with `cargo verus build --offline --locked --release`, send the same
`examples/life-loss.json` request to each process. Compare complete JSON
results and exit codes first, then alternate the execution order for 100
samples per binary after ten warmups per binary. Wall time includes process
start, stdin, JSON decoding, the transition, and reading stdout/stderr.
This run includes the duplicate-key handling in the Rust executable. The
driver is `cargo run --locked --release --example compare_cli -- LEFT RIGHT REQUEST_JSON`.

| Executable | Median | p95 | Binary size |
| --- | ---: | ---: | ---: |
| Lean M0 | 18.17 ms | 19.25 ms | 101 MiB |
| Rust v1 (optimized, verified `i64` case) | 1.75 ms | 2.07 ms | 692 KiB |

The timings are local single-request process measurements. They do not
measure transition throughput or predict game, combat, or loop performance.
