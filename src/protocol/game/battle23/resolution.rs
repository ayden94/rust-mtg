use super::*;

fn boost(tx: &mut Tx, id: Id, (power, toughness): (i64, i64)) -> Result<()> {
    effects::permanents::modify_for(
        tx,
        id,
        vec![Modification::Adjust { power, toughness }],
        true,
    )
}

fn annihilate(tx: &mut Tx, player: Seat, n: u16) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let mut options: Vec<_> = field
        .iter()
        .filter(|o| o.controller == Some(player))
        .map(|o| o.id)
        .collect();
    let mut selected = vec![];
    while !options.is_empty() && selected.len() < usize::from(n) {
        tx.spend()?;
        let index = tx.choose(
            player,
            "702.86a",
            options.iter().map(|id| json!(id)).collect(),
        )?;
        selected.push(options.remove(index));
    }
    let mut events = Vec::new();
    for id in selected {
        tx.emit(&["701.21a"], "sacrificed", json!({"object":id}));
        let o = tx.game.object(id)?;
        let ids = zones::group_move(
            tx,
            Movement {
                id,
                zone: Zone::Graveyard,
                player: o.owner,
                bottom: false,
            },
            &field,
        )?;
        let [fresh] = ids.as_slice() else {
            return Err(unsupported("731.3c", "multipleSacrificeComponents"));
        };
        let clue = field.iter().any(|o| {
            o.id == id
                && o.front
                    .subtypes
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("Clue"))
        });
        for event in [Signal::Leaves, Signal::Dies, Signal::SacrificedClue] {
            if event == Signal::SacrificedClue && !clue
                || event == Signal::Dies && tx.game.object(*fresh)?.zone != Zone::Graveyard
            {
                continue;
            }
            events.push(Occurrence {
                event,
                actor: player,
                object: Some(id),
                related: Some(*fresh),
            });
        }
    }
    zones::reconcile_control(tx, &field)?;
    settle::observe_batch(tx, &field, &events)
}

impl Pending {
    pub(in crate::protocol::game) fn target(
        &self,
        game: &Game,
        f: &Frame,
        o: &Object,
    ) -> Result<bool> {
        Ok(match self {
            Self::Mentor => {
                let field = layers::evaluate(game)?;
                let source = field
                    .iter()
                    .find(|x| x.id == f.source)
                    .map(|x| &x.front)
                    .or(f.last_known.as_deref());
                game.combat.attacks.iter().any(|a| a.attacker == o.id)
                    && source.is_some_and(|s| o.front.power < s.power)
            }
            Self::Provoke(seat) => o.controller == Some(*seat),
            _ => true,
        })
    }

    pub(in crate::protocol::game) fn resolve(&self, tx: &mut Tx, f: &Frame) -> Result<()> {
        let id = f.source;
        let actor = f.controller;
        let target = || match f.targets.as_slice() {
            [Target::Object(t)] => Ok(*t),
            _ => Err(Stop::InvalidState {
                reason: "combatTarget",
            }),
        };
        let plus =
            |tx: &mut Tx, id, n| mechanics::change(tx, f, Target::Object(id), Change::Plus, n);
        tx.emit(
            &[self.rule()],
            "combatAbility",
            json!({"source":id,"battle23":self}),
        );
        match *self {
            Self::Rampage(n) => {
                let count = tx
                    .game
                    .combat
                    .blocks
                    .iter()
                    .filter(|b| b.attacker == id)
                    .count();
                let x = kernel::rampage(n, u32::try_from(count).map_err(|_| capacity())?);
                if x != 0 {
                    boost(tx, id, (x, x))?;
                }
            }
            Self::Bushido(n) => boost(tx, id, (i64::from(n), i64::from(n)))?,
            Self::Flanking(blocker) => boost(tx, blocker, (-1, -1))?,
            Self::Frenzy(n) => boost(tx, id, (i64::from(n), 0))?,
            Self::Exalted(attacker) => boost(tx, attacker, (1, 1))?,
            Self::Melee(n) => boost(tx, id, (i64::from(n), i64::from(n)))?,
            Self::BattleCry => {
                for a in tx.game.combat.attacks.clone() {
                    if a.attacker != id {
                        boost(tx, a.attacker, (1, 0))?;
                    }
                }
            }
            Self::Enlist(recruit, old) => {
                let power = layers::evaluate(&tx.game)?
                    .iter()
                    .find(|o| o.id == recruit)
                    .map_or(old, |o| o.front.power);
                boost(tx, id, (power, 0))?;
            }
            Self::Provoke(_) => {
                let blocker = target()?;
                if tx.choose(actor, self.rule(), vec![json!(false), json!(true)])? == 1 {
                    tx.game.combat.battle23.push(Block {
                        blocker,
                        attacker: id,
                    });
                    if let Some(o) = layers::evaluate(&tx.game)?
                        .iter()
                        .find(|o| o.id == blocker && o.status.tapped)
                    {
                        effects::set_tapped(tx, o, false)?;
                    }
                }
            }
            Self::Mentor => {
                let t = target()?;
                plus(tx, t, 1)?;
                settle::observe(
                    tx,
                    &layers::evaluate(&tx.game)?,
                    Occurrence {
                        event: Signal::Mentored,
                        actor,
                        object: Some(id),
                        related: Some(t),
                    },
                )?;
            }
            Self::Dethrone => plus(tx, id, 1)?,
            Self::Training => {
                let old = tx.game.object(id).map(|o| o.status.plus).ok();
                plus(tx, id, 1)?;
                if old.is_some_and(|n| tx.game.object(id).is_ok_and(|o| o.status.plus > n)) {
                    mechanics::completed(tx, Signal::Trained, actor, Some(id))?;
                }
            }
            Self::Renown(n) => {
                if tx.game.objects.iter().any(|o| {
                    o.id == id && o.zone == Zone::Battlefield && !o.status.battle23.renowned
                }) {
                    plus(tx, id, u64::from(n))?;
                    tx.game.object_mut(id)?.status.battle23.renowned = true;
                }
            }
            Self::Afflict(seat, n) => {
                mechanics::change(tx, f, Target::Player(seat), Change::LoseLife, u64::from(n))?
            }
            Self::Poisonous(seat, n) => {
                mechanics::change(tx, f, Target::Player(seat), Change::Poison, u64::from(n))?
            }
            Self::Ingest(player) => {
                if let Some(o) = tx
                    .game
                    .objects
                    .iter()
                    .find(|o| o.owner == player && o.zone == Zone::Library)
                {
                    zones::relocate(
                        tx,
                        Movement {
                            id: o.id,
                            player,
                            zone: Zone::Exile,
                            bottom: false,
                        },
                    )?;
                }
            }
            Self::Annihilator(seat, n) => annihilate(tx, seat, n)?,
            Self::Firebending(n) => {
                let player = tx.game.player_mut(actor)?;
                player.mana[3] = player.mana[3]
                    .checked_add(u64::from(n))
                    .ok_or_else(capacity)?;
                player.battle23 = player
                    .battle23
                    .checked_add(u64::from(n))
                    .ok_or_else(capacity)?;
                mechanics::completed(tx, Signal::Firebent, actor, Some(id))?;
            }
            Self::Decayed => arrival::delay(tx, f, (&[id], false))?,
            Self::Myriad(seat, ref snapshot) => arrival::myriad(tx, f, (seat, snapshot))?,
            Self::Mobilize(n) => arrival::mobilize(tx, f, n)?,
            Self::Ninjutsu(ref defender) => {
                if tx
                    .game
                    .objects
                    .iter()
                    .any(|o| o.id == id && matches!(o.zone, Zone::Hand | Zone::Command))
                {
                    enter(tx, f, defender)?;
                }
            }
            Self::Sneak(_) => {}
        }
        Ok(())
    }
}
