use super::{Attack, Block, CombatError, Combatant, Engagement, Hit, ObjectId, Seat, StrikeStep,
    check_damage, declare_attackers, declare_blockers, find};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(in crate::protocol::mechanics) enum CombatCursor {
    Attackers,
    AfterAttackers,
    Blockers { remaining: Vec<Seat> },
    AfterBlockers,
    Damage { step: StrikeStep },
    AfterDamage { next: Option<StrikeStep> },
    EndCombat,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::protocol::mechanics) struct Combat {
    pub(in crate::protocol::mechanics) active: Seat,
    opponents: Vec<Seat>,
    declared_defenders: Vec<Seat>,
    engagements: Vec<Engagement>,
    blocking: Vec<ObjectId>,
    first_eligible: Vec<ObjectId>,
    pub(in crate::protocol::mechanics) cursor: CombatCursor,
}

pub(in crate::protocol::mechanics) enum CombatAction {
    Attack { actor: Seat, attacks: Vec<Attack> },
    Block { actor: Seat, blocks: Vec<Block> },
    Assign { batch: Vec<Hit> },
    EndPriority,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::protocol::mechanics) enum CombatEvent {
    TapAttackers { objects: Vec<ObjectId> },
    DealDamage { batch: Vec<Hit> },
}

impl Combat {
    pub(in crate::protocol::mechanics) fn new(active: Seat, opponents: Vec<Seat>) -> Self {
        Self { active, opponents, declared_defenders: Vec::new(), engagements: Vec::new(),
            blocking: Vec::new(), first_eligible: Vec::new(), cursor: CombatCursor::Attackers }
    }

    pub(in crate::protocol::mechanics) fn engagements(&self) -> &[Engagement] { &self.engagements }

    pub(in crate::protocol::mechanics) fn clear_participants(&mut self) {
        self.engagements.clear();
        self.blocking.clear();
    }

    pub(in crate::protocol::mechanics) fn remove(&mut self, id: &ObjectId) {
        self.engagements.retain(|e| e.attack.attacker != *id);
        for engagement in &mut self.engagements {
            engagement.blockers.retain(|blocker| blocker != id);
        }
        self.blocking.retain(|blocker| blocker != id);
    }

    pub(in crate::protocol::mechanics) fn participants(&self) -> impl Iterator<Item = &ObjectId> {
        self.engagements.iter().map(|e| &e.attack.attacker).chain(&self.blocking)
    }

    pub(in crate::protocol::mechanics) fn departure(&mut self, seat: &Seat) {
        self.opponents.retain(|opponent| opponent != seat);
        for engagement in &mut self.engagements {
            if engagement.attack.defender == *seat { engagement.defender_present = false; }
        }
        if let CombatCursor::Blockers { remaining } = &mut self.cursor {
            remaining.retain(|defender| defender != seat);
            if remaining.is_empty() { self.cursor = CombatCursor::AfterBlockers; }
        }
    }

    pub(in crate::protocol::mechanics) fn advance(
        &mut self, board: &[Combatant], action: CombatAction,
    ) -> Result<Option<CombatEvent>, CombatError> {
        match (&mut self.cursor, action) {
            (CombatCursor::Attackers, CombatAction::Attack { actor, attacks }) => {
                if actor != self.active { return Err(CombatError::Attackers); }
                let (engagements, objects) = declare_attackers(board, &actor, &self.opponents, attacks)?;
                for engagement in &engagements {
                    let seat = &engagement.attack.defender;
                    if !self.declared_defenders.contains(seat) { self.declared_defenders.push(seat.clone()); }
                }
                self.engagements = engagements;
                self.cursor = CombatCursor::AfterAttackers;
                Ok(Some(CombatEvent::TapAttackers { objects }))
            }
            (CombatCursor::AfterAttackers, CombatAction::EndPriority) => {
                let remaining: Vec<_> = self.opponents.iter()
                    .filter(|seat| self.declared_defenders.contains(seat)).cloned().collect();
                self.cursor = if self.declared_defenders.is_empty() { CombatCursor::EndCombat }
                    else if remaining.is_empty() { CombatCursor::AfterBlockers }
                    else { CombatCursor::Blockers { remaining } };
                Ok(None)
            }
            (CombatCursor::Blockers { remaining }, CombatAction::Block { actor, blocks }) => {
                if remaining.first() != Some(&actor) { return Err(CombatError::Blockers); }
                declare_blockers(board, &actor, &mut self.engagements, &blocks)?;
                self.blocking.extend(blocks.into_iter().map(|block| block.blocker));
                remaining.remove(0);
                if remaining.is_empty() { self.cursor = CombatCursor::AfterBlockers; }
                Ok(None)
            }
            (CombatCursor::AfterBlockers, CombatAction::EndPriority) => {
                self.first_eligible = self.participants().filter(|id|
                    find(board, id).is_some_and(|creature| StrikeStep::First.eligible(creature)))
                    .cloned().collect();
                self.cursor = CombatCursor::Damage {
                    step: if self.first_eligible.is_empty() { StrikeStep::Single } else { StrikeStep::First },
                };
                Ok(None)
            }
            (CombatCursor::Damage { step }, CombatAction::Assign { batch }) => {
                check_damage(board, &self.engagements, step, &batch, None)?;
                let first_eligible = std::mem::take(&mut self.first_eligible);
                let next = matches!(step, StrikeStep::First).then_some(StrikeStep::Second { first_eligible });
                self.cursor = CombatCursor::AfterDamage { next };
                Ok(Some(CombatEvent::DealDamage { batch }))
            }
            (CombatCursor::AfterDamage { next }, CombatAction::EndPriority) => {
                self.cursor = next.take().map_or(CombatCursor::EndCombat, |step| CombatCursor::Damage { step });
                Ok(None)
            }
            _ => Err(CombatError::WrongStep),
        }
    }
}
