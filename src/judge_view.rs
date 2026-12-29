use crate::judge_zones::Place;
use vstd::prelude::*;

verus! {

pub enum Visibility {
    Count,
    Masked,
    Inspect,
}

// CR 400.2, 401.2–3, 402.3, 406.3, 708.5, 708.9. No grants to
// inspect hidden cards are inferred from team membership or previous zones.
pub fn visibility(
    zone: Place, owner: u8, controller: Option<u8>, viewer: u8, down: bool, ended: bool,
) -> (result: Visibility)
    ensures
        (result is Inspect) <==> (
            (zone is Hand && owner == viewer && !down)
            || ((zone is Battlefield || zone is Stack)
                && (!down || controller == Some(viewer) || ended))
            || ((zone is Graveyard || zone is Exile || zone is Command) && !down)
        ),
        (result is Masked) <==> (
            (zone is Battlefield || zone is Stack)
                && down && controller != Some(viewer) && !ended
        ),
        zone is Library ==> result is Count,
        zone is Hand && owner != viewer ==> result is Count,
        zone is Exile && down ==> result is Count,
{
    match zone {
        Place::Library => Visibility::Count,
        Place::Hand => {
            if owner == viewer && !down { Visibility::Inspect } else { Visibility::Count }
        },
        Place::Battlefield | Place::Stack => {
            let controls = match controller {
                Some(seat) => seat == viewer,
                None => false,
            };
            if down && !controls && !ended { Visibility::Masked } else { Visibility::Inspect }
        },
        Place::Graveyard | Place::Exile | Place::Command => {
            if down { Visibility::Count } else { Visibility::Inspect }
        },
    }
}

}
