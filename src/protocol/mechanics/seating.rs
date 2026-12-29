use super::Seat;
use serde::Serialize;
use std::collections::HashSet;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Seating {
    turn_order: Vec<Seat>,
    departed: Vec<Seat>,
}

impl Seating {
    pub(super) fn new(turn_order: Vec<Seat>) -> Option<Self> {
        (turn_order.len() >= 2 && turn_order.iter().collect::<HashSet<_>>().len() == turn_order.len())
            .then_some(Self { turn_order, departed: Vec::new() })
    }

    pub(super) fn is_present(&self, seat: &Seat) -> bool {
        self.turn_order.contains(seat) && !self.departed.contains(seat)
    }

    pub(super) fn present(&self) -> impl Iterator<Item = &Seat> {
        self.turn_order.iter().filter(|seat| self.is_present(seat))
    }

    pub(super) fn after(&self, seat: &Seat) -> impl Iterator<Item = &Seat> {
        let index = self.turn_order.iter().position(|entry| entry == seat);
        index.into_iter().flat_map(|i| self.turn_order[i + 1..].iter().chain(&self.turn_order[..i]))
            .filter(|entry| self.is_present(entry))
    }

    pub(super) fn apnap(&self, active: &Seat) -> Vec<Seat> {
        self.turn_order.iter().find(|seat| *seat == active)
            .filter(|seat| self.is_present(seat)).into_iter().chain(self.after(active)).cloned().collect()
    }

    pub(super) fn leave(&mut self, seat: &Seat) -> bool {
        if !self.is_present(seat) { return false; }
        self.departed.insert(0, seat.clone());
        true
    }

    pub(super) fn outcome(&self) -> Option<Outcome> {
        let mut present = self.present();
        let Some(seat) = present.next() else { return Some(Outcome::Draw) };
        present.next().is_none().then(|| Outcome::Winner { seat: seat.clone() })
    }
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Outcome {
    Winner { seat: Seat },
    Draw,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(super) struct Priority {
    pub(super) holder: Seat,
    passed: Vec<Seat>,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum AfterPass {
    HandOff(Priority),
    ResolveTop,
    EndStep,
}

impl Priority {
    pub(super) fn new(holder: Seat) -> Self { Self { holder, passed: Vec::new() } }

    pub(super) fn take_action(&self, seats: &Seating, actor: &Seat) -> Option<Self> {
        (actor == &self.holder && seats.is_present(actor)).then(|| Self::new(actor.clone()))
    }

    pub(super) fn pass(mut self, seats: &Seating, actor: &Seat, stack_empty: bool) -> Option<AfterPass> {
        if actor != &self.holder || !seats.is_present(actor) { return None; }
        self.passed.retain(|seat| seat != actor);
        self.passed.insert(0, actor.clone());
        if seats.present().any(|seat| !self.passed.contains(seat)) {
            if let Some(holder) = seats.after(&self.holder).next() {
                self.holder = holder.clone();
                return Some(AfterPass::HandOff(self));
            }
        }
        Some(if stack_empty { AfterPass::EndStep } else { AfterPass::ResolveTop })
    }

    pub(super) fn on_departure(self, seats: &Seating) -> Option<Self> {
        if seats.is_present(&self.holder) { return Some(self); }
        seats.after(&self.holder).next().cloned().map(Self::new)
    }
}
