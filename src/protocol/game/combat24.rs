use super::*;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Conditions {
    pub attack_tax: u16,
    pub tax_attacking_controller: u16,
    pub block_tax: u16,
    pub attack_life: u16,
    pub block_life: u16,
    pub additional_blocks: u16,
    pub maximum_blockers: Option<u16>,
    #[serde(deserialize_with = "permanent_type")]
    pub attack_requires_control: Option<Kind>,
}

fn permanent_type<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> std::result::Result<Option<Kind>, D::Error> {
    let kind = Option::<Kind>::deserialize(input)?;
    match kind {
        Some(Kind::Instant | Kind::Sorcery | Kind::Kindred | Kind::Conspiracy) => Err(
            serde::de::Error::custom("attackRequiresControl requires a permanent type"),
        ),
        Some(
            Kind::Artifact
            | Kind::Battle
            | Kind::Creature
            | Kind::Enchantment
            | Kind::Land
            | Kind::Planeswalker,
        )
        | None => Ok(kind),
    }
}

pub(super) fn conditions(o: &Object) -> Conditions {
    o.front.combat24.unwrap_or_default()
}

pub(super) struct CandidateCosts {
    pub requires_payment: bool,
    pub taxed_players: std::collections::BTreeSet<Seat>,
}

// 508.1d checks the original attack requirements, but a player need not
// elect a cost that would arise only after this candidate taps (508.1f).
// Project the candidate without issuing a tap, observing triggers or paying.
pub(super) fn candidate_costs(
    game: &Game,
    candidate: &Object,
    field: &[Object],
) -> Result<CandidateCosts> {
    let projected;
    let priced = if game.layers.is_empty() || candidate.front.keywords.contains(&Keyword::Vigilance)
    {
        field
    } else {
        let mut preview = game.clone();
        preview.object_mut(candidate.id)?.status.tapped = true;
        projected = layers::evaluate(&preview)?;
        &projected
    };
    let cost = attack_conditions(priced, candidate.id)?;
    let taxed_players = priced
        .iter()
        .filter(|o| conditions(o).tax_attacking_controller > 0)
        .filter_map(|o| o.controller)
        .collect();
    Ok(CandidateCosts {
        requires_payment: cost.attack_tax > 0 || cost.attack_life > 0,
        taxed_players,
    })
}

fn attack_conditions(field: &[Object], id: Id) -> Result<Conditions> {
    field
        .iter()
        .find(|o| o.id == id)
        .map(conditions)
        .ok_or_else(|| unsupported("508.1h", "attackerChangedDuringDeclaration"))
}

#[derive(Default)]
pub(super) struct Price {
    pub mana: u64,
    pub life: u64,
}

impl Price {
    pub(super) fn add_attack(&mut self, field: &[Object], attack: &Attack) -> Result<()> {
        let cost = attack_conditions(field, attack.attacker)?;
        self.add(cost.attack_tax, cost.attack_life)?;
        if let Target::Player(seat) = attack.defender {
            for source in field.iter().filter(|o| o.controller == Some(seat)) {
                self.add(conditions(source).tax_attacking_controller, 0)?;
            }
        }
        Ok(())
    }

    pub(super) fn add(&mut self, mana: u16, life: u16) -> Result<()> {
        self.mana = self
            .mana
            .checked_add(u64::from(mana))
            .ok_or_else(capacity)?;
        self.life = self
            .life
            .checked_add(u64::from(life))
            .ok_or_else(capacity)?;
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Payment {
    mana_sources: Vec<Id>,
    mana: Option<Mana>,
}

impl Payment {
    pub(super) fn pay(
        self,
        tx: &mut Tx,
        actor: Seat,
        mut taxes: std::collections::BTreeMap<Seat, Price>,
    ) -> Result<()> {
        let (lock, window, pay) = if tx.game.step == Step::DeclareAttackers {
            ("508.1h", "508.1i", "508.1j")
        } else {
            ("509.1d", "509.1e", "509.1f")
        };
        taxes.retain(|_, price| price.mana != 0 || price.life != 0);
        let mut payers = taxes
            .iter()
            .filter(|(_, price)| price.mana != 0)
            .map(|(&p, _)| p);
        let explicit = payers.next().unwrap_or(actor);
        if self.mana.is_some() && payers.next().is_some() {
            return Err(unsupported(pay, "multipleDeclarationManaPayments"));
        }
        for price in taxes.values() {
            tx.emit(
                &[lock],
                "declarationCostLocked",
                json!({"generic":price.mana,"life":price.life}),
            );
        }
        for id in self.mana_sources {
            tx.spend()?;
            let seat = payer(&tx.game, actor, id)?;
            if taxes.get(&seat).is_none_or(|p| p.mana == 0) {
                return Err(illegal(window, "noDeclarationManaCost"));
            }
            casting::payment_mana(tx, seat, id)?;
        }
        taxes.entry(explicit).or_default();
        for (seat, price) in taxes {
            let mana = self.mana.filter(|_| seat == explicit);
            price.debit(tx, seat, (pay, mana))?;
        }
        Ok(())
    }
}

pub(super) fn payer(game: &Game, actor: Seat, source: Id) -> Result<Seat> {
    if game.teams26.is_none()
        || !game.waiting_for_turn_action()
        || !matches!(game.step, Step::DeclareAttackers | Step::DeclareBlockers)
    {
        return Ok(actor);
    }
    layers::evaluate(game)?
        .iter()
        .find(|o| o.id == source)
        .and_then(|o| o.controller)
        .filter(|&seat| game.same_side(actor, seat))
        .ok_or_else(|| illegal("602.2", "notControlled"))
}

impl Price {
    fn debit(
        self,
        tx: &mut Tx,
        actor: Seat,
        (pay, payment): (&'static str, Option<Mana>),
    ) -> Result<()> {
        let total = self.mana;
        let pool = tx.game.player(actor)?.mana;
        let mut remaining = pool;
        if let Some(mana) = payment {
            if mana.iter().map(|&n| u128::from(n)).sum::<u128>() != u128::from(total) {
                return Err(illegal(pay, "declarationPayment"));
            }
            for (balance, paid) in remaining.iter_mut().zip(mana) {
                *balance = balance
                    .checked_sub(paid)
                    .ok_or_else(|| illegal(pay, "declarationPayment"))?;
            }
        } else {
            let mut due = total;
            if pool.iter().map(|&n| u128::from(n)).sum::<u128>() < u128::from(due) {
                return Err(illegal(pay, "declarationPayment"));
            }
            while due > 0 {
                tx.spend()?;
                let lanes: Vec<_> = (0..6).filter(|&i| remaining[i] > 0).collect();
                let i = lanes[tx.choose(actor, pay, lanes.iter().map(|i| json!(i)).collect())?];
                // All distributions are possible: choose one unit when several
                // lanes remain. A forced last lane pays the entire balance.
                let amount = if lanes.len() == 1 { due } else { 1 };
                let (unpaid, balance) = crate::judge_combat24::spend_lane(amount, remaining[i]);
                due -= amount - unpaid;
                remaining[i] = balance;
            }
        }
        tx.game.player_mut(actor)?.mana = remaining;
        tx.spent_red(actor)?;
        if self.life != 0 {
            let payer = tx.game.player(actor)?;
            if tx.game.pool_has(actor, |p| p.cant_lose_life)?
                || !crate::judge_casting::affordable(payer.life, self.life)
            {
                return Err(illegal("119.4", "declarationLife"));
            }
            changes::apply(
                tx,
                Adjustment {
                    kind: Change::LoseLife,
                    source: None,
                    face: None,
                    controller: actor,
                    target: Target::Player(actor),
                    amount: self.life,
                    combat: false,
                },
            )?;
        }
        if total != 0 || self.life != 0 {
            tx.emit(
                &[pay],
                "declarationCostPaid",
                json!({"actor":actor,"generic":total,"life":self.life}),
            );
        }
        Ok(())
    }
}
