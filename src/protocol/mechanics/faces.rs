use super::{Keyword, Seat, layers::{Permanent, RuleText}};
use crate::protocol::{play::mana::Cost, state::{Characteristics, ObjectId}};
use serde::Deserialize;
use crate::face_transition as transition;

#[derive(Deserialize)]
pub(super) struct Face {
    characteristics: Characteristics,
    keywords: Vec<Keyword>,
    text: Vec<RuleText>,
}

impl Face {
    fn can_be_permanent(&self) -> bool {
        !self.characteristics.card_types.iter().any(|kind| kind == "Instant" || kind == "Sorcery")
    }
}

type Layout = transition::Layout<Face>;
type Definition = transition::Definition<Face>;
type Orientation = transition::Orientation<Face>;
use transition::Zone as FaceZone;
type FacedObject = transition::Object<ObjectId, Seat, Face>;

#[derive(Deserialize)]
#[serde(remote = "Layout", rename_all = "camelCase")]
enum LayoutWire {
    Single,
    Transforming { back: Face },
    Modal { back: Face },
}

#[derive(Deserialize)]
#[serde(remote = "Definition")]
struct DefinitionWire {
    front: Face,
    #[serde(with = "LayoutWire")]
    layout: Layout,
}

#[derive(Deserialize)]
#[serde(remote = "Orientation", rename_all = "camelCase")]
enum OrientationWire {
    Front,
    Back,
    Down { visible: Box<Face> },
}

#[derive(Deserialize)]
#[serde(remote = "FaceZone", rename_all = "camelCase")]
enum ZoneWire {
    Battlefield,
    Stack,
    Elsewhere,
}

#[derive(Deserialize)]
#[serde(remote = "FacedObject")]
struct ObjectWire {
    id: ObjectId,
    controller: Seat,
    #[serde(with = "DefinitionWire")]
    definition: Definition,
    #[serde(with = "ZoneWire")]
    zone: FaceZone,
    #[serde(with = "OrientationWire")]
    orientation: Orientation,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FacedPermanent {
    #[serde(with = "ObjectWire")]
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

    pub(super) fn front_permanent(&self) -> bool { self.definition.front.can_be_permanent() }

    pub(super) fn transform_permanent(&mut self) -> bool {
        let back_permanent = matches!(&self.definition.layout, Layout::Transforming { back } if back.can_be_permanent());
        self.transform(self.front_permanent(), back_permanent)
    }
}
