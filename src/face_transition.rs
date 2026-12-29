use vstd::prelude::*;

verus! {

pub enum Zone { Battlefield, Stack, Elsewhere }
pub enum Orientation<F> { Front, Back, Down { visible: Box<F> } }
pub enum Layout<F> { Single, Transforming { back: F }, Modal { back: F } }
pub struct Definition<F> {
    pub front: F,
    pub layout: Layout<F>,
}
pub struct Object<I, C, F> {
    pub id: I,
    pub controller: C,
    pub definition: Definition<F>,
    pub zone: Zone,
    pub orientation: Orientation<F>,
}

pub enum TurnUpError { InvalidFace, Casting }

impl<I, C, F> Object<I, C, F> {
    pub fn transform(&mut self, front_permanent: bool, back_permanent: bool) -> (ok: bool)
        ensures
            final(self).id == old(self).id,
            final(self).definition == old(self).definition,
            final(self).controller == old(self).controller,
            final(self).zone == old(self).zone,
            ok == (old(self).zone is Battlefield && old(self).definition.layout is Transforming
                && ((old(self).orientation is Front && back_permanent)
                    || (old(self).orientation is Back && front_permanent))),
            ok && old(self).orientation is Front ==> final(self).orientation is Back,
            ok && old(self).orientation is Back ==> final(self).orientation is Front,
            !ok ==> *final(self) == *old(self),
    {
        if !matches!(self.zone, Zone::Battlefield)
            || !matches!(self.definition.layout, Layout::Transforming { .. }) {
            return false;
        }
        match self.orientation {
            Orientation::Front if back_permanent => self.orientation = Orientation::Back,
            Orientation::Back if front_permanent => self.orientation = Orientation::Front,
            _ => return false,
        }
        true
    }

    pub fn paid_turn_up<P>(&mut self, controlled: bool, front_permanent: bool,
        payment: Option<Option<P>>) -> (result: Result<P, TurnUpError>)
        ensures
            final(self).id == old(self).id,
            final(self).definition == old(self).definition,
            final(self).controller == old(self).controller,
            final(self).zone == old(self).zone,
            result is Ok <==> (old(self).zone is Battlefield && old(self).orientation is Down
                && controlled && front_permanent && payment is Some && payment->Some_0 is Some),
            match result {
                Ok(remaining) => payment == Some(Some(remaining)) && final(self).orientation is Front,
                Err(_) => *final(self) == *old(self),
            },
    {
        if !matches!(self.zone, Zone::Battlefield) || !matches!(self.orientation, Orientation::Down { .. })
            || !controlled || !front_permanent {
            return Err(TurnUpError::InvalidFace);
        }
        match payment {
            None => Err(TurnUpError::InvalidFace),
            Some(None) => Err(TurnUpError::Casting),
            Some(Some(remaining)) => {
                self.orientation = Orientation::Front;
                Ok(remaining)
            },
        }
    }
}

}
