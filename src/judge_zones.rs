use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub enum Place {
    Library, Hand, Battlefield, Graveyard, Stack, Exile, Command,
}

fn same(a: Place, b: Place) -> (r: bool)
    ensures r == (a == b),
{
    match a {
        Place::Library => matches!(b, Place::Library),
        Place::Hand => matches!(b, Place::Hand),
        Place::Battlefield => matches!(b, Place::Battlefield),
        Place::Graveyard => matches!(b, Place::Graveyard),
        Place::Stack => matches!(b, Place::Stack),
        Place::Exile => matches!(b, Place::Exile),
        Place::Command => matches!(b, Place::Command),
    }
}

#[derive(Clone, Copy)]
pub enum Disposition {
    Stay, Position, Arrive,
}

pub struct Destination {
    pub disposition: Disposition,
    pub id: u64,
    pub card: u64,
    pub player: u8,
}

pub open spec fn prevented(origin: Place, to: Place, token: bool, instant_or_sorcery: bool) -> bool {
    (token && origin != Place::Battlefield && origin != to)
        || (instant_or_sorcery && to == Place::Battlefield)
}

pub open spec fn renews(origin: Place, to: Place) -> bool {
    origin != to || to == Place::Exile || to == Place::Command
}

pub struct Source {
    pub zone: Place,
    pub token: bool,
    pub instant_or_sorcery: bool,
    pub id: u64,
    pub card: u64,
    pub owner: u8,
}

pub fn destination(source: Source, to: Place, fresh: u64, requested: u8) -> (r: Option<Destination>)
    ensures
        r.is_none() <==> (!prevented(source.zone, to, source.token, source.instant_or_sorcery)
            && renews(source.zone, to) && fresh <= source.id),
        r matches Some(d) ==> {
            let blocked = prevented(source.zone, to, source.token, source.instant_or_sorcery);
            &&& d.card == source.card
            &&& d.player == (if to is Library || to is Hand || to is Graveyard { source.owner } else { requested })
            &&& (d.disposition is Arrive) <==> (!blocked && renews(source.zone, to))
            &&& (d.disposition is Position) <==> (!blocked && !renews(source.zone, to) && to == Place::Library)
            &&& if d.disposition is Arrive { d.id == fresh && source.id < d.id } else { d.id == source.id }
        },
{
    let origin = source.zone;
    let token = source.token;
    let instant_or_sorcery = source.instant_or_sorcery;
    let old = source.id;
    let card = source.card;
    let owner = source.owner;
    let player = match to {
        Place::Library | Place::Hand | Place::Graveyard => owner,
        _ => requested,
    };
    let different = !same(origin, to);
    let disposition = if (token && !matches!(origin, Place::Battlefield) && different)
        || (instant_or_sorcery && matches!(to, Place::Battlefield)) {
        Disposition::Stay
    } else if different || matches!(to, Place::Exile | Place::Command) {
        if fresh <= old { return None; }
        Disposition::Arrive
    } else if matches!(to, Place::Library) {
        Disposition::Position
    } else {
        Disposition::Stay
    };
    let id = if matches!(disposition, Disposition::Arrive) { fresh } else { old };
    Some(Destination { disposition, id, card, player })
}

}
