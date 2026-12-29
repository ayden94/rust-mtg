# v8 keyword actions (`perform`)

Use a `perform` effect in an effect program. For example, if only permanent
12 and player 1 have counters, this command proliferates on 12 but not 1:

```json
{
  "actor": 0,
  "action": {
    "type": "apply",
    "effects": [
      {"type":"perform","instruction":{"kind":"proliferate","subject":"controller"}}
    ]
  },
  "choices": [1, 0]
}
```

`subject` uses the normal v8 syntax: `"controller"`, `"source"`, `"related"`,
`{"player":1}`, `{"object":12}` or `{"target":0}`. Only the last denotes a
declared target slot. Choices are zero-based, and a single forced option
consumes no input. Retry `choiceRequired` with the full sequence for that
command. The adjudicator and its choices are trusted, not a private view.

## Player subjects

| `kind` | Extra fields | Behavior |
| --- | --- | --- |
| `proliferate` | — | One `[null, recipient]` decision per eligible permanent in battlefield order, then each eligible live player in APNAP order. Index 0 skips, 1 selects. The selected counter kinds are frozen before applying any changes. Includes `plus`, `minus`, `loyalty`, `defense`, and player `poison` only (701.34a). |
| `populate` | — | Choose a controlled creature token by object ID. Eligibility uses current characteristics; the new token uses only copiable values. No candidate means no token. Double-faced originals return `unsupported` (701.36, 707.2, 707.8a). |
| `bolster` | `count` u64 | Choose among controlled creatures tied for lowest evaluated toughness; propose that many +1/+1 counters (701.39a). |
| `blight` | `count` u64 | Mandatory instruction, not an optional payment: choose a controlled creature for −1/−1 counters (701.68a). |
| `amass` | `count` u64, `subtype` `"Zombie"` or `"Orc"` | Create a black 0/0 Army of that subtype if needed, then choose a controlled Army creature. Add counters and, if missing, the subtype as a continuous effect, not a copiable change (701.47). Other subtype parameters return `unsupported`. |
| `investigate` | — | Same Clue with an activated ability as `special` → `investigate` (701.16a). |

## Permanent subjects

- `adapt` with `count` (u64) proposes +1/+1 counters only when the permanent
  has none of that kind (701.46a).
- `explore` reveals the controller's top card. A land moves to hand without
  a draw. Otherwise propose a +1/+1 counter, even on an empty library. For
  a revealed nonland, index 0 keeps it on top and 1 moves it to the graveyard
  (701.44a–c).
- `connive` with `count` (u16; use 1 for ordinary connive) draws through the
  replacement engine. Then the controller chooses up to that many cards,
  stopping only when the hand runs out. Each pick names a current hand ID;
  picks are in final graveyard order, top first. The counter proposal counts
  nonlands actually discarded, not cards drawn. Zero does nothing (701.50).

These are individual actions, not simultaneous multi-permanent explore or
connive. A departed `"source"` can use the ability frame's `lastController`
for those two actions. A missing target is skipped; arbitrary retired object
IDs carry no last-known information. Card checks use front faces (712.6a).

## Support

`{"type":"perform","instruction":{"kind":"support","count":2}}` uses the
frame's entire declared target list, not resolution-time choices. Set the
ability's `targetKind` to `"creature"`, `minTargets` to 0 and `maxTargets`
to `count` (u8). Do not mix distinct target groups. A permanent ability
cannot support its own source. Each still-legal target receives one
+1/+1 counter proposal (701.41a, 608.2b). A trusted direct `apply` has no
targets. Use a stack frame or cast/activate to exercise targeted support.

All counter changes use the existing replacement and post-command
state-based action machinery. Events report actions and proposed amounts;
use `change` events for amounts actually placed. No shared team poison,
additional counter types, keyword-specific trigger signals, or new
cross-instruction references are introduced.
