# v8 · Delayed triggers and intervening conditions

In an [adjudication](ADJUDICATION.md) effect program, install a listener
at the point `schedule` executes, not when the spell is cast:

```json
{
  "type": "schedule",
  "instruction": {
    "kind": "next",
    "trigger": {
      "event": "endStep",
      "controlled": true,
      "condition": {"kind": "lifeAtLeast", "amount": 40},
      "effects": [{"type": "win", "subject": "controller"}]
    }
  }
}
```

`controlled` restricts the event actor to the ability controller (here,
that player's end step). `itself` filters object events by source ID.
Ordinary and delayed triggers accept `condition`: `lifeAtLeast` or
`lifeAtMost` with `amount`, `drawsAtLeast` with `count`, `emptyHand` or
`yourTurn`. These concern the controller. Check at the event and again
on resolution, not continuously (603.4).

* `next` is consumed on triggering, not on resolution. A failed initial
  condition leaves it available. `eachThisTurn` can trigger repeatedly
  until cleanup (603.7a–b, 514.2). Waiting abilities share ordinary APNAP
  ordering and command replay (603.3b).
* The resolving spell or ability supplies its controller and source
  (603.7d–e). The trusted `apply` probe has no physical source. Source
  departure can change damage's last-known information without transferring
  the delayed ability.
* Optional `instruction.remember` accepts an object subject, e.g.
  `{"target":0}` during a targeted spell's resolution. It binds `related`
  to that incarnation instead of the later event's related ID. A changed
  face keeps the binding; a new zone identity does not (603.7c, 400.7).
  This does not select targets for the delayed ability.

For `next` on `attacks`, simultaneous attackers are a controller choice
(603.7b). `next` on `enters`, `leaves`, `dies` or `damage` returns
`unsupported`: individual notifications cannot identify the full batch.
`eachThisTurn` accepts those notifications. Gain events supply no related
object. Static replacement and action-permission creators (603.7f–g),
resolution counts (603.7h), and targeted delayed triggers are not encoded.

[Verus](src/judge_triggers.rs) checks enqueue and retention decisions,
not event production, JSON decoding, or stack execution. The
[CLI tests](tests/judge_triggers.rs) exercise the integrated behavior.
