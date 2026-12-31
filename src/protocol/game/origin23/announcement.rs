use super::*;
use casting::Window;

#[derive(Default)]
pub(in crate::protocol::game) struct Plan {
    pub history: Option<History>,
    pub access: bool,
    pub alternative: bool,
    pub back: bool,
}

impl Plan {
    pub(in crate::protocol::game) fn install(self, o: &mut Object) {
        o.status.origin23 = self.history;
        o.status.transformed |= self.back;
        o.status.face_down = self.history == Some(History::Disguise);
    }
}

pub(in crate::protocol::game) fn announce(
    tx: &mut Tx,
    card: &mut Object,
    request: (Seat, &Proposal, Window),
) -> Result<Plan> {
    use Profile::*;
    let (actor, p, window) = request;
    let mut plan = Plan::default();
    let fused =
        p.origin23 == Some(Choice::Cast) && matches!(card.front.origin23.as_deref(), Some(Fuse));
    if !fused {
        objects21::select(card, p.half)?;
    }
    let history = card.status.origin23;
    let spell_only = card
        .front
        .types
        .iter()
        .any(|k| matches!(k, Kind::Instant | Kind::Sorcery));
    let profile = card.front.origin23.clone();
    let profile = profile.as_deref();
    let offered = match window {
        Window::Origin23(i) => Some(i),
        _ => None,
    };
    if matches!(profile, Some(Aftermath)) {
        if card.split.is_none() || card.zone != Zone::Graveyard {
            return Err(illegal("702.127a", "aftermathZone"));
        }
        plan.history = Some(History::Aftermath);
        plan.access = card.owner == actor;
        tx.emit(&["702.127a"], "aftermath", json!({"half":p.half}));
    }
    if p.origin23.is_none() && offered.is_none() {
        if matches!(profile, Some(Rebound)) && card.zone == Zone::Hand && !p.back_face && spell_only
        {
            plan.history = Some(History::Rebound);
        }
        if let Some(History::Warped(t)) = history {
            plan.access |= actor == card.owner && kernel::turn_access(Some(t), tx.game.turn, false);
        }
        if matches!(profile, Some(Mayhem { cost: None })) {
            plan.access |= card.owner == actor && mayhem(card, tx.game.turn);
            if plan.access {
                tx.emit(&["702.187c"], "mayhem", json!({"object":card.id}));
            }
        }
        return Ok(plan);
    }
    if card.token
        || p.back_face
        || p.airbend
        || p.mutate
        || matches!(window, Window::Discover(_))
        || matches!(window, Window::Instruction(order) if order.free)
        || offered.is_some() && p.origin23.is_some()
    {
        return Err(illegal("118.9a", "incompatibleOrigin"));
    }
    if p.origin23 == Some(Choice::Tap) && !matches!(profile, Some(Harmonize { .. })) {
        return Err(illegal("702.180b", "notHarmonize"));
    }
    let mut zone = None;
    let mut alternative = None;
    let (mark, rule) = if p.origin23 == Some(Choice::Disguise) {
        if card.front.disguise.is_none() {
            return Err(illegal("702.168c", "noDisguise"));
        }
        card.front = masked(true);
        alternative = Some(Cost {
            generic: 3,
            ..Cost::default()
        });
        (Some(History::Disguise), "702.168a")
    } else {
        let profile = profile.ok_or_else(|| illegal("601.3", "missingOriginAbility"))?;
        match (profile, offered) {
            (Madness { cost }, Some(Instruction::Madness))
            | (Miracle { cost }, Some(Instruction::Miracle)) => {
                alternative = Some(cost.clone());
                (
                    None,
                    if matches!(profile, Madness { .. }) {
                        "702.35b"
                    } else {
                        "702.94a"
                    },
                )
            }
            (Suspend { .. }, Some(Instruction::Suspend)) => {
                alternative = Some(Cost::default());
                (Some(History::SuspendedCast(actor)), "702.62d")
            }
            (Rebound, Some(Instruction::Rebound)) => {
                alternative = Some(Cost::default());
                (None, "702.88b")
            }
            (_, Some(_)) => return Err(illegal("608.2g", "mismatchedCastTrigger")),
            (Flashback { cost }, None) if spell_only => {
                zone = Some(Zone::Graveyard);
                alternative = Some(cost.clone());
                (Some(History::Flashback), "702.34a")
            }
            (Retrace, None) => {
                zone = Some(Zone::Graveyard);
                card.front
                    .spell
                    .get_or_insert_default()
                    .mandatory
                    .push(Cost {
                        special: vec![SpecialCost::Discard { kind: Kind::Land }],
                        ..Cost::default()
                    });
                (None, "702.81a")
            }
            (JumpStart, None) if spell_only => {
                zone = Some(Zone::Graveyard);
                card.front
                    .spell
                    .get_or_insert_default()
                    .mandatory
                    .push(Cost {
                        discard: 1,
                        ..Cost::default()
                    });
                (Some(History::JumpStart), "702.133a")
            }
            (Escape { cost, .. }, None) => {
                zone = Some(Zone::Graveyard);
                alternative = Some(cost.clone());
                (Some(History::Escaped), "702.138a")
            }
            (Harmonize { cost }, None) => {
                zone = Some(Zone::Graveyard);
                let mut cost = cost.clone();
                if p.origin23 == Some(Choice::Tap) {
                    let a = card.front.spell.get_or_insert_default();
                    a.reduction = characteristics::harmonize(tx, (actor, p), a.reduction)?;
                    cost.special.insert(
                        0,
                        SpecialCost::Tap {
                            kind: Some(Kind::Creature),
                        },
                    );
                }
                alternative = Some(cost);
                (Some(History::Harmonize), "702.180a")
            }
            (Mayhem { cost }, None) if mayhem(card, tx.game.turn) => {
                zone = Some(Zone::Graveyard);
                alternative.clone_from(cost);
                (
                    None,
                    if cost.is_some() {
                        "702.187b"
                    } else {
                        "702.187c"
                    },
                )
            }
            (Disturb { cost } | MoreThanMeetsTheEye { cost }, None) => {
                card.front = card
                    .back
                    .clone()
                    .filter(|_| !card.modal)
                    .ok_or_else(|| illegal("712.8c", "transformingBackRequired"))?;
                plan.back = true;
                alternative = Some(cost.clone());
                if matches!(profile, Disturb { .. }) {
                    zone = Some(Zone::Graveyard);
                    (Some(History::Disturb), "702.146a")
                } else {
                    (Some(History::Converted), "702.162a")
                }
            }
            (Evoke { cost } | Blitz { cost } | Dash { cost } | Warp { cost }, None) => {
                alternative = Some(cost.clone());
                match profile {
                    Evoke { .. } => (Some(History::Evoke), "702.74a"),
                    Blitz { .. } => (Some(History::Blitz), "702.152a"),
                    Dash { .. } => (Some(History::Dash), "702.109a"),
                    _ => {
                        zone = Some(Zone::Hand);
                        (Some(History::Warp), "702.185a")
                    }
                }
            }
            (Foretell { cost }, None) => {
                zone = Some(Zone::Exile);
                special::later(tx, history, false)?;
                card.status.face_down = false;
                alternative = Some(cost.clone());
                (Some(History::ForetoldCast), "702.143a")
            }
            (Plot { .. }, None) => {
                zone = Some(Zone::Exile);
                special::later(tx, history, true)?;
                casting::priority(&tx.game, actor, true)?;
                alternative = Some(Cost::default());
                (None, "702.170d")
            }
            (Prototype { .. }, None) => {
                prototype(&mut card.front)?;
                (Some(History::Prototype), "702.160a")
            }
            (Fuse, None) if p.half.is_none() => {
                zone = Some(Zone::Hand);
                card.front = characteristics::fuse(card)?;
                (Some(History::Fused), "702.102a")
            }
            (Aftermath, None) => (Some(History::Aftermath), "702.127a"),
            _ => return Err(illegal("601.3", "unavailableOrigin")),
        }
    };
    if let Some(required) = zone {
        if actor != card.owner || card.zone != required {
            return Err(illegal(rule, "originZone"));
        }
        plan.access = true;
    }
    if let Some(cost) = alternative {
        if p.alternative.is_some() || p.x != 0 {
            return Err(illegal("118.9a", "multipleAlternativeCosts"));
        }
        card.front.spell.get_or_insert_default().cost = Some(cost);
        plan.alternative = true;
    }
    plan.history = mark;
    tx.emit(
        &[rule],
        "keywordCast",
        json!({"object":card.id,"from":card.zone,"actor":actor}),
    );
    Ok(plan)
}
