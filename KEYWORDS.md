# v8 special effects

Use a `special` effect wherever an effect program is accepted. For example,
this trusted `apply` command searches the actor's three-card library, selects
the first matching land, reveals it, puts it into hand and shuffles the rest:

```json
{
  "actor": 0,
  "action": {
    "type": "apply",
    "effects": [{
      "type": "special",
      "instruction": {
        "kind": "search",
        "subject": "controller",
        "filter": {"type": "land"},
        "reveal": true,
        "permutation": [2, 1, 0]
      }
    }]
  },
  "choices": [1]
}
```

All instructions take a player `subject`, using the existing effect subject
syntax. The player acts on their own library or creates the token. An absent
or illegal resolving target is skipped. As elsewhere, `adjudicate` returns
trusted state, events and replay options, **not** a redacted player view.

## Library actions

- `revealTop` and `lookTop` take `count` (u16), limited to the available
  cards. A `reveal` event identifies cards shown to everyone. A `lookTop`
  event identifies only the indicated viewer and the objects they saw.
  Neither moves cards. These are momentary instructions, not continuous
  visibility permissions or tracking of cards still revealed during a
  later shuffle (CR 609.3, 701.20a–e).
- `reorderTop` takes the same `count`. After looking, the owner chooses
  the next top card repeatedly from remaining object IDs in original order.
  The last card needs no answer. Other slots and identities are unchanged
  (400.5, 401.4). This is not a shuffle.
- `shuffle` takes `permutation`, a complete list of zero-based source
  indices in destination order, top first. `[2,0,1]` on `[A,B,C]` gives
  `[C,A,B]`. Empty and singleton libraries require `[]` and `[0]` and
  still generate a shuffle event (701.24a, 701.24e).
- `search` takes `filter`, `permutation` and optional `reveal` (default
  false). Filters are `"any"`, `{"type":"creature"}`, `{"subtype":"Elf"}`
  or `{"manaValueAtMost":2}`. Use a `Kind` for type; subtype matching ignores
  ASCII case. Only the front face counts (712.6a). A quality filter offers
  `null` first for failure to find, then matching IDs top first. `"any"`
  must find one card when possible. A found card moves to hand via ordinary
  zone movement, not draw. The shuffle always happens, even on failure to
  find (701.23a–e). Supply the permutation of the **entire pre-search**
  library. The engine drops the chosen card from that order. To make the
  whole search and shuffle optional, wrap the effect in `optional`.

Only choices with multiple options consume an index. Retry the command
with the entire answer prefix after `choiceRequired`. A shuffle witness is
**not a player decision**. A trusted caller must supply independently
randomized, private permutations. The engine does not sample, measure
randomness or enforce secrecy. `src/judge_keywords.rs` proves the successful
inverse check's length, bounds and round-trip property. The adapter checks
both directions before using a permutation; witness construction, filtering,
object swaps, and the transaction are outside that proof.

## Tokens

`{"kind":"investigate","subject":"controller"}` creates a Clue and records
investigation (701.16a). `{"kind":"create","subject":"controller","token":"food"}`
creates one predefined token. Supported values are `food`, `walker`, `shard`,
`clue` and `mutagen` (111.4, 111.10b/d/e/f/v). These use typed faces and
ordinary activated abilities, with costs, targeting and resolution handled
by the same paths as other permanents. No behavior is inferred from names.
`treasure` returns `unsupported` (111.10a): the fixed-lane tap path cannot
also sacrifice and choose a color, and a stack-based activation would
violate 605.3b.

No search outside the player's own library, multi-card search, library
search replacement, or new reveal/search/shuffle/investigate trigger signal
is modeled. Events do not grant persistent access to hidden zones.
