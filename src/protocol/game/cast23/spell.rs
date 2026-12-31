use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spell {
    #[serde(deserialize_with = "copies::spell_frame")]
    pub(in crate::protocol::game) frame: Frame,
    pub(in crate::protocol::game) face: Face,
    offspring: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    price_choices: Option<price23::Paid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    impending: Option<ImpendingChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    permanent_choices: Option<PermanentChoices>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ImpendingChoice {
    Regular,
    Alternative(usize),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PermanentChoices {
    origin: Option<origin23::History>,
    bestowed: bool,
}

impl PermanentChoices {
    fn relevant(face: &Face) -> bool {
        use origin23::Profile::*;
        matches!(
            face.origin23.as_deref(),
            Some(Evoke { .. } | Dash { .. } | Blitz { .. } | Warp { .. } | Prototype { .. })
        ) || face
            .links23
            .iter()
            .any(|p| matches!(p, links23::Profile::Bestow { .. }))
    }

    // 707.10 copies paid choices, not the fact that a card was cast from
    // a particular zone (Escape, Rebound) or by a particular player (Suspend).
    fn origin(history: Option<origin23::History>) -> Option<origin23::History> {
        use origin23::History::*;
        history.filter(|h| matches!(h, Evoke | Dash | Blitz | Warp | Prototype))
    }
}

impl Spell {
    pub(in crate::protocol::game) fn capture(frame: Frame, face: Face, status: &Permanent) -> Self {
        let impending = face
            .counter23
            .iter()
            .any(|p| matches!(p, counter23::Profile::Impending { .. }))
            .then(|| {
                status
                    .counter23
                    .impending
                    .map_or(ImpendingChoice::Regular, ImpendingChoice::Alternative)
            });
        Self {
            permanent_choices: PermanentChoices::relevant(&face).then(|| PermanentChoices {
                origin: PermanentChoices::origin(status.origin23),
                bestowed: status.bestowed,
            }),
            frame,
            face,
            offspring: status.offspring_paid.clone(),
            price_choices: status
                .price23
                .as_ref()
                .and_then(price23::Paid::copied_choices),
            impending,
        }
    }

    pub(in crate::protocol::game) fn copy_status(&self, timestamp: u64) -> Result<Permanent> {
        let mut status = Permanent {
            timestamp,
            spell_copy: true,
            offspring_paid: self.offspring.clone(),
            price23: self
                .price_choices
                .as_ref()
                .and_then(price23::Paid::copied_choices),
            ..Permanent::default()
        };
        if PermanentChoices::relevant(&self.face) {
            let choices = self
                .permanent_choices
                .as_ref()
                .ok_or_else(|| unsupported("707.10", "missingPermanentChoices"))?;
            status.origin23 = PermanentChoices::origin(choices.origin);
            status.bestowed = choices.bestowed;
        }
        for profile in &self.face.counter23 {
            match profile {
                counter23::Profile::Ravenous => {
                    status.counter23.x = self.frame.announced_x.unwrap_or(0)
                }
                counter23::Profile::Impending { .. } => {
                    status.counter23.impending = match self.impending {
                        Some(ImpendingChoice::Regular) => None,
                        Some(ImpendingChoice::Alternative(i)) => Some(i),
                        None => return Err(unsupported("707.10", "missingImpendingChoice")),
                    };
                }
                _ => {}
            }
        }
        Ok(status)
    }
}
