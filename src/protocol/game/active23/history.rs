use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct History {
    pub beamed: bool,
    pub forecast: std::collections::BTreeMap<usize, u64>,
    pub exhausted: Vec<usize>,
    pub level: u64,
    pub charge: u64,
    pub saddled: bool,
    pub embalmed: bool,
    pub encore: Option<Seat>,
    pub materials: Vec<Id>,
    pub reconfigured: bool,
}

impl History {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }

    pub(in crate::protocol::game) fn validate(&self, game: &Game, object: &Object) -> Result<()> {
        if self.empty() {
            return Ok(());
        }
        let permanent = self.saddled
            || self.level != 0
            || self.charge != 0
            || self.encore.is_some()
            || self.embalmed
            || !self.materials.is_empty()
            || self.reconfigured
            || !self.exhausted.is_empty();
        if permanent && object.zone != Zone::Battlefield
            || self.beamed && (object.zone != Zone::Stack || object.stack_face().active23.is_none())
            || self.reconfigured
                && !matches!(
                    object.status.attached_to,
                    Some(attachments::Host::Object(_))
                )
            || self.embalmed && !object.token
            || self
                .encore
                .is_some_and(|p| !object.token || usize::from(p) >= game.players.len())
            || self
                .forecast
                .values()
                .any(|&turn| object.zone != Zone::Hand || turn == 0 || turn > game.turn)
            || self
                .materials
                .iter()
                .any(|&id| id == 0 || id >= game.next_id)
            || self.materials.windows(2).any(|w| w[0] >= w[1])
            || self
                .exhausted
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != self.exhausted.len()
        {
            return Err(Stop::InvalidState {
                reason: "keywordHistory",
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Marker {
    LevelAtLeast(u64),
    ChargeAtLeast(u64),
    Saddled,
    Embalmed,
}

impl Marker {
    pub(in crate::protocol::game) fn matches(&self, history: &History) -> bool {
        match self {
            Self::LevelAtLeast(n) => history.level >= *n,
            Self::ChargeAtLeast(n) => history.charge >= *n,
            Self::Saddled => history.saddled,
            Self::Embalmed => history.embalmed,
        }
    }
}
