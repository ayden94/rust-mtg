# M1: object and zone validation

This milestone extends the M0 life CLI. Its comparison oracle is `mtg` built from
`lean-mtg` commit `13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2`.

The v2 scope is trusted state validation, one move or recorded shuffle,
multi-action replay, and baseline player view. Physical card IDs and current
object IDs are distinct. An ordinary move preserves the card, assigns the
allocator's current ID, increments the allocator, and clears counters. A
failed replay includes the action index and returns no partial state. The
view does not authenticate its supplied viewer.

`cargo test --locked --test v2` covers five process regressions, including
feeding the snapshot returned at `u64::MAX` into a second move. During
snapshot development, requests matched Lean for 75 runs (11 core scenarios, five numeric/shape
probes, and 59 generated moves and shuffles). JSON values and exit codes were
compared, excluding only diagnostics on rejected requests. The 64-bit
allocator boundary was compared without converting numbers to floating point.

The 11 core requests are in `conformance/m1-differential.json`. Run them
against both CLIs from the Rust root with `LEAN_MTG_BIN` set to the pinned
executable:

```sh
MTG_CONFORMANCE_FIXTURES=conformance/m1-differential.json \
  cargo test --locked --test conformance -- --ignored
```

`cargo verus focus --locked` verified the executable `u64` cursor increment
that moves call, including its overflow signal. The fallback uses arbitrary
precision, so `u64::MAX` still yields a fresh ID and a valid incremented
cursor. Neither the fallback arithmetic, full structural preservation after
move, permutation preservation after shuffle, nor visibility noninterference
are currently Verus theorems. Tests here are not proof equivalents for those
Lean claims.
