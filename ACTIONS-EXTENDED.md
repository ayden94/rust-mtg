# v8 `action` instructions

For example, `{"type":"action","instruction":{"kind":"exchangeLife","first":"controller","second":{"target":0}}}`
exchanges life totals with the player in the first target slot. Declare that target normally.
All subjects use the existing v8 syntax. Like `perform`, choices belong to the resolving
command; replay the whole prefix after `choiceRequired`. Events are trusted adjudication
evidence, not a private player view.

| `kind` | Fields | Resolution |
| --- | --- | --- |
| `exchangeLife` | `first`, `second` (players) | Freeze both old totals. A lower player's `cantGainLife` prevents both legs. Otherwise propose the difference through the life replacement and trigger engine. Equal totals do not trigger or consume a replacement (701.12a,c). |
| `exchangeControl` | `first`, `second` (permanents) | Use current evaluated controllers. If either permanent is gone, or the controllers match, create no effects. Otherwise create two ongoing layer-2 changes with the same timestamp; neither object changes zones (701.12a,b). |
| `clash` | `subject` (player) | Choose a live opponent, reveal both library tops, then choose top (0) or bottom (1) in APNAP order. The `clash` event reports the winner, or `null` on a tie. A single revealed card beats an empty library even with mana value zero (701.30a–d). |
| `fateseal` | `opponent` (opponent of the frame controller), `count` (u16) | The frame controller inspects up to `count` cards, chooses top/bottom for each, then orders each group top-first. Non-inspected cards retain their order and identities (701.29a). |
| `recruit` | `subject` (player) | Draw through replacements, discard one card if possible, and create a white 1/1 Human Soldier only for a nonland discard. A prohibited draw does not cancel the discard (701.70a). |
| `learn` | `subject` (player) | Choose `decline`, `outsideLesson`, or one of the offered hand IDs to discard and then draw. The outside branch returns `unsupported` without committing the action: snapshots have no outside-game collection (701.48a). |
| `heal` | `subject` (permanent) | Remove all marked damage, not counters or deathtouch history (701.69a). |

**Scope.** This is not a general exchange operator for zones, text boxes, or arbitrary
numbers. The game snapshot does not encode a prohibition on life loss; `cantLose`
means *cannot lose the game*. A life exchange with a redirect or change-of-kind
replacement for life gain/loss returns `unsupported` rather than evaluating a
potentially overlapping pair in sequence. Control exchange does not adjudicate an
attacked permanent changing controllers during combat. Clash compares the front-face
mana values supplied by the snapshot and reports its winner; it does not supply a
new cross-instruction conditional. No goad, suspect, or detain designation is implied.
