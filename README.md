# rust-mtg

Run a Magic: The Gathering ruling from a JSON snapshot. The Rust CLI applies
commands in order and returns the resulting state, events and rule references.
It covers a subset of the Comprehensive Rules (CR). It expects trusted card
facts and choices; it does not interpret card text or authenticate players.

## Run your first ruling

Run these commands from the repository root with Rust `1.100.1`. No Lean
checkout or card database is required. Each invocation reads one request
from stdin and writes one JSON response to stdout.

```sh
cargo run --locked --release < examples/integrated-combat.json
cargo run --locked --release < examples/entry-and-intervention.json
cargo run --locked -- --cr-inventory 400.3
cargo run --locked -- --cr-inventory --v8
```

| Input | What to check in the response |
| --- | --- |
| [Combat](examples/integrated-combat.json) | `status: "applied"`, `committed: 19`. Player 1 has 17 life in `postcombatMain`. |
| [Entry and intervention](examples/entry-and-intervention.json) | `committed: 13`. Player 0 has 21 life at `endStep` after prevention and a delayed trigger. |
| `--cr-inventory 400.3` | Compare the historical `audit` with the separate `v8` evidence for one clause. |
| `--cr-inventory --v8` | Inspect clauses with execution evidence. The count is not an implementation percentage. |

To change a command, start with the [two-command example](docs/README.md#play-a-land-and-use-it).
Check `status` before continuing: exit code 0 can also mean a choice is missing.
Keep the full response private. Share only the [player view](docs/setup.md#player-views).

## Verify the engine

Put Verus `0.2026.12.06.d8ac11a` on `PATH` to match [CI](.github/workflows/check.yml).
The [contract map](docs/verification.md#contract-map) lists what each proof
guarantees and which inputs the Rust adapter supplies.

```sh
cargo verus focus --locked -- --no-cheating
cargo test --locked --all-targets
```

## Documentation

| Task | Start here |
| --- | --- |
| Build a request and interpret the result | [v8 operations](docs/README.md#operations) and [programs](docs/README.md#composing-programs) |
| Look up a clause or interpret audit results | [CR inventory](rules/README.md) and [audit format](rules/AUDIT.md) |
| Check which v8 behaviors have passing CLI cases | [M18 execution baseline](rules/README.md#m18-execution-baseline) |
| Check what is implemented or planned | [Delivery plan and roadmap](TODO.md) |
| Reproduce v1–v7 comparisons or inspect past measurements | [Historical scenarios and Lean comparisons](docs/history/README.md) |
