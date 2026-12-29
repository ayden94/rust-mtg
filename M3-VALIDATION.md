# M3: combo scenario validation

The baseline is
the `lean-mtg` v4 runner at `13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2`.

The comparison used actual stdin/stdout processes. Exit code, JSON value
including ordered rule-linked traces, and stderr match in 70 requests;
only explanatory text on rejected requests is excluded:

| Requests | Scenarios |
| ---: | --- |
| 18 | Basalt and Mana Reflection, fuel checkpoints, two applicable replacements, ordering mistakes, and taking or declining an optional ability |
| 16 | Druid with and without Vizier through two cycles, paying the cost before the ability resolves |
| 15 | Doll/Pariah recurrence as ordinary v4 states, and Seal of Cleansing destroying an object while its old ability is still on the stack |
| 21 | Original effect composition, token creation and ceasing, mixed-controller APNAP, duplicate order rejection, and own-death exact-graveyard identity |

No named card determines engine behavior: the fixtures declare typed
profiles. The dying fixture's conditional trigger saw its pre-death counter
and returned the physical card to hand as a new object. A second queued
death trigger could not follow the card into its new zone.

The v4 orchestration and structural snapshot validation are still outside
Verus. The runner calls previously verified bounded payment and priority
functions, but there is no new proof of whole-event replacement, APNAP,
last-known state, or arbitrary-precision reserve equivariance. Matching the
shared traces is not evidence of a general loop verdict or proof. The
Lean `Reserve` identities and the v5 replay/certificate checks must be
handled explicitly before claiming M4 parity.
