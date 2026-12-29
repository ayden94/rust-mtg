use super::{Keyword, Seat, layers::{Permanent, RuleText}};
use crate::protocol::{play::mana::Cost, state::{Characteristics, ObjectId}};
use serde::Deserialize;

#[derive(Deserialize)]
struct Face {
    characteristics: Characteristics,
    keywords: Vec<Keyword>,
    text: Vec<RuleText>,
}

impl Face {
    fn can_be_permanent(&self) -> bool {
        !self.characteristics.card_types.iter().any(|kind| kind == "Instant" || kind == "Sorcery")
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Layout {
    Single,
    Transforming { back: Face },
    Modal { back: Face },
}

#[derive(Deserialize)]
struct Definition {
    front: Face,
    layout: Layout,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Orientation {
    Front,
    Back,
    Down { visible: Box<Face> },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum FaceZone {
    Battlefield,
    Stack,
    Elsewhere,
}

#[derive(Deserialize)]
pub(super) struct FacedObject {
    pub(super) id: ObjectId,
    controller: Seat,
    definition: Definition,
    zone: FaceZone,
    orientation: Orientation,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FacedPermanent {
    pub(super) printed: FacedObject,
    pub(super) turn_up_cost: Option<Cost>,
}

impl FacedObject {
    pub(super) fn public_on_battlefield(&self) -> Option<Permanent> {
        if !matches!(self.zone, FaceZone::Battlefield) { return None; }
        let face = match &self.orientation {
            Orientation::Front => &self.definition.front,
            Orientation::Back => match &self.definition.layout {
                Layout::Single => return None,
                Layout::Transforming { back } | Layout::Modal { back } => back,
            },
            Orientation::Down { visible } => visible.as_ref(),
        };
        Some(Permanent { object: self.id.clone(), controller: self.controller.clone(),
            characteristics: face.characteristics.clone(), keywords: face.keywords.clone(), text: face.text.clone() })
    }

    pub(super) fn is_concealed(&self) -> bool { matches!(self.orientation, Orientation::Down { .. }) }

    pub(super) fn can_turn_up(&self) -> bool {
        matches!(self.zone, FaceZone::Battlefield) && self.is_concealed() && self.definition.front.can_be_permanent()
    }

    pub(super) fn turn_up(&mut self) { self.orientation = Orientation::Front; }

    pub(super) fn transform(&mut self) -> bool {
        if !matches!(self.zone, FaceZone::Battlefield) { return false; }
        match (&self.definition.layout, &self.orientation) {
            (Layout::Transforming { back }, Orientation::Front) if back.can_be_permanent() => {
                self.orientation = Orientation::Back;
                true
            }
            (Layout::Transforming { .. }, Orientation::Back) if self.definition.front.can_be_permanent() => {
                self.orientation = Orientation::Front;
                true
            }
            _ => false,
        }
    }
}
