use super::*;
use crate::judge_origin23 as kernel;
use serde::Serialize;

mod announcement;
mod characteristics;
mod events;
mod special;

pub(super) use announcement::announce;
pub(super) use characteristics::{fuse, grant, masked, prototype};
pub(super) use events::{discarded, drawn, resolve, tick, upkeep};
pub(super) use special::{counters, finish, prepare};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Profile {
    Flashback {
        cost: Cost,
    },
    Madness {
        cost: Cost,
    },
    Suspend {
        cost: Cost,
        counters: std::num::NonZeroU64,
    },
    Evoke {
        cost: Cost,
    },
    Retrace,
    Unearth {
        cost: Cost,
    },
    Rebound,
    Miracle {
        cost: Cost,
    },
    Fuse,
    Dash {
        cost: Cost,
    },
    Aftermath,
    JumpStart,
    Escape {
        cost: Cost,
        #[serde(default)]
        plus: u64,
        grant: Option<Keyword>,
    },
    Foretell {
        cost: Cost,
    },
    Disturb {
        cost: Cost,
    },
    Blitz {
        cost: Cost,
    },
    Prototype {
        cost: hidden22::ManaCost,
        power: i64,
        toughness: i64,
    },
    MoreThanMeetsTheEye {
        cost: Cost,
    },
    Plot {
        cost: Cost,
    },
    Harmonize {
        cost: Cost,
    },
    Warp {
        cost: Cost,
    },
    Mayhem {
        cost: Option<Cost>,
    },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Choice {
    Cast,
    Tap,
    Disguise,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum History {
    Flashback,
    Madness,
    SuspendedCast(Seat),
    Evoke,
    Unearthed,
    Rebound,
    Fused,
    Dash,
    Aftermath,
    JumpStart,
    Escaped,
    Foretold(u64),
    ForetoldCast,
    Disturb,
    Blitz,
    Prototype,
    Converted,
    Disguise,
    Plotted(u64),
    Harmonize,
    Warp,
    Warped(u64),
    Discarded(u64),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Instruction {
    Madness,
    Miracle,
    Rebound,
    Countdown,
    Suspend,
    Unearth,
    Warp,
}

impl Instruction {
    fn effect(self) -> Effect {
        Effect::Origin23 { instruction: self }
    }
}

pub(super) fn redirect(object: &Object) -> Option<&'static str> {
    use History::*;
    match (object.zone, object.status.origin23?) {
        (Zone::Stack, Flashback) => Some("702.34a"),
        (Zone::Stack, JumpStart) => Some("702.133a"),
        (Zone::Stack, Harmonize) => Some("702.180a"),
        (Zone::Stack, Aftermath) => Some("702.127a"),
        (Zone::Battlefield, Unearthed) => Some("702.84a"),
        _ => None,
    }
}

pub(super) fn mayhem(card: &Object, turn: u64) -> bool {
    let discarded = match card.status.origin23 {
        Some(History::Discarded(t)) => Some(t),
        _ => None,
    };
    card.zone == Zone::Graveyard && kernel::turn_access(discarded, turn, true)
}

pub(super) fn validate(o: &Object, turn: u64) -> Result<()> {
    use History::*;
    let Some(history) = o.status.origin23 else {
        return Ok(());
    };
    let valid = match history {
        Foretold(t) => o.zone == Zone::Exile && o.status.face_down && t <= turn,
        Plotted(t) | Warped(t) => o.zone == Zone::Exile && !o.status.face_down && t <= turn,
        Discarded(t) => o.zone == Zone::Graveyard && t <= turn,
        Madness => o.zone == Zone::Exile,
        Unearthed => o.zone == Zone::Battlefield,
        Fused => o.zone == Zone::Stack && o.split.is_some() && o.status.half.is_none(),
        Flashback | JumpStart | Harmonize | Aftermath | Rebound | ForetoldCast => {
            o.zone == Zone::Stack
        }
        Evoke | Dash | Blitz | Warp | Escaped | Prototype | Converted | Disturb | Disguise
        | SuspendedCast(_) => matches!(o.zone, Zone::Stack | Zone::Battlefield),
    };
    let face = match o.status.half {
        Some(objects21::Half::Right) => o.split.as_deref().unwrap_or(&o.front),
        _ => &o.front,
    };
    let matches_profile = match history {
        Flashback => matches!(face.origin23.as_deref(), Some(Profile::Flashback { .. })),
        Madness => matches!(face.origin23.as_deref(), Some(Profile::Madness { .. })),
        SuspendedCast(actor) => {
            actor == o.owner && matches!(face.origin23.as_deref(), Some(Profile::Suspend { .. }))
        }
        Evoke => matches!(face.origin23.as_deref(), Some(Profile::Evoke { .. })),
        Unearthed => matches!(face.origin23.as_deref(), Some(Profile::Unearth { .. })),
        Rebound => matches!(face.origin23.as_deref(), Some(Profile::Rebound)),
        Fused => matches!(face.origin23.as_deref(), Some(Profile::Fuse)),
        Dash => matches!(face.origin23.as_deref(), Some(Profile::Dash { .. })),
        Aftermath => {
            o.split.is_some() && matches!(face.origin23.as_deref(), Some(Profile::Aftermath))
        }
        JumpStart => matches!(face.origin23.as_deref(), Some(Profile::JumpStart)),
        Escaped => matches!(face.origin23.as_deref(), Some(Profile::Escape { .. })),
        Foretold(_) | ForetoldCast => {
            matches!(face.origin23.as_deref(), Some(Profile::Foretell { .. }))
        }
        Disturb => matches!(face.origin23.as_deref(), Some(Profile::Disturb { .. })),
        Blitz => matches!(face.origin23.as_deref(), Some(Profile::Blitz { .. })),
        Prototype => matches!(face.origin23.as_deref(), Some(Profile::Prototype { .. })),
        Converted => matches!(
            face.origin23.as_deref(),
            Some(Profile::MoreThanMeetsTheEye { .. })
        ),
        Disguise => face.disguise.is_some(),
        Plotted(_) => matches!(face.origin23.as_deref(), Some(Profile::Plot { .. })),
        Harmonize => matches!(face.origin23.as_deref(), Some(Profile::Harmonize { .. })),
        Warp | Warped(_) => matches!(face.origin23.as_deref(), Some(Profile::Warp { .. })),
        Discarded(_) => matches!(face.origin23.as_deref(), Some(Profile::Mayhem { .. })),
    };
    if valid && matches_profile {
        Ok(())
    } else {
        Err(Stop::InvalidState {
            reason: "origin23History",
        })
    }
}

pub(super) fn carry(o: &Object, destination: Zone) -> Option<History> {
    if o.zone != Zone::Stack || destination != Zone::Battlefield {
        return None;
    }
    match o.status.origin23 {
        Some(History::ForetoldCast) => None,
        Some(History::SuspendedCast(_)) if !o.stack_face().types.contains(&Kind::Creature) => None,
        history => history,
    }
}

pub(super) fn suspended(o: &Object) -> bool {
    o.zone == Zone::Exile
        && !o.status.face_down
        && o.status.time > 0
        && matches!(o.front.origin23.as_deref(), Some(Profile::Suspend { .. }))
}
