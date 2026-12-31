use super::*;
use serde::Serialize;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Profile {
    Soulshift {
        limit: u64,
    },
    Dredge {
        count: u16,
    },
    Haunt {
        #[serde(default)]
        effects: Vec<Effect>,
    },
    Recover {
        #[serde(default)]
        required: Mana,
        #[serde(default)]
        generic: u64,
        #[serde(default)]
        life: u64,
    },
    Champion {
        selector: Selector,
    },
    Hideaway {
        count: u16,
    },
    LivingWeapon,
    Soulbond,
    Bestow {
        cost: Cost,
    },
    Exploit {
        #[serde(default)]
        effects: Vec<Effect>,
    },
    Afterlife {
        count: u16,
    },
    ForMirrodin,
    JobSelect,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Haunt,
    Recover {
        required: Mana,
        generic: u64,
        life: u64,
    },
    Champion {
        slot: usize,
        selector: Selector,
    },
    ReturnChampion {
        slot: usize,
    },
    Hideaway {
        count: u16,
    },
    Equipment {
        token: Token,
    },
    Soulbond {
        entrant: Id,
    },
    Exploit,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Token {
    Germ,
    Rebel,
    Hero,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Link {
    Haunted { host: Id },
    Championed { source: Id, slot: usize },
    Hidden { source: Id, viewers: u32 },
    Paired { partner: Id, controller: Seat },
}

impl Profile {
    pub(in crate::protocol::game::links23) fn rule(&self) -> &'static str {
        match self {
            Self::Soulshift { .. } => "702.46a",
            Self::Dredge { .. } => "702.52a",
            Self::Haunt { .. } => "702.55a",
            Self::Recover { .. } => "702.59a",
            Self::Champion { .. } => "702.72a",
            Self::Hideaway { .. } => "702.75a",
            Self::LivingWeapon => "702.92a",
            Self::Soulbond => "702.95a",
            Self::Bestow { .. } => "702.103a",
            Self::Exploit { .. } => "702.110a",
            Self::Afterlife { .. } => "702.135a",
            Self::ForMirrodin => "702.163a",
            Self::JobSelect => "702.182a",
        }
    }
}

pub(in crate::protocol::game) fn validate(game: &Game, o: &Object) -> Result<()> {
    let identity = |id| id != 0 && id < game.next_id;
    let valid = match o.status.links23 {
        None => true,
        Some(Link::Haunted { host }) => {
            o.zone == Zone::Exile && !o.status.face_down && identity(host)
        }
        Some(Link::Championed { source, .. }) => o.zone == Zone::Exile && identity(source),
        Some(Link::Hidden { source, viewers }) => {
            o.zone == Zone::Exile
                && o.status.face_down
                && identity(source)
                && viewers != 0
                && u64::from(viewers) < (1u64 << game.players.len())
        }
        Some(Link::Paired {
            partner,
            controller,
        }) => {
            o.zone == Zone::Battlefield
                && identity(partner)
                && partner != o.id
                && usize::from(controller) < game.players.len()
        }
    };
    if !valid
        || o.status.bestowed
            && (!matches!(o.zone, Zone::Stack | Zone::Battlefield)
                || o.status.face_down
                || o.zone == Zone::Battlefield && o.status.attached_to.is_none())
    {
        return Err(Stop::InvalidState {
            reason: "links23Designation",
        });
    }
    Ok(())
}
