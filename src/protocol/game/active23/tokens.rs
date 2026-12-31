use super::*;
use definitions::{Characteristic, Definition};

pub(super) fn create(tx: &mut Tx, f: &Frame, work: &Work) -> Result<()> {
    let actor = f.controller;
    let mut face = f
        .last_known
        .as_deref()
        .ok_or(Stop::InvalidState {
            reason: "copySource",
        })?
        .clone();
    let opponents: Vec<_> = tx
        .game
        .apnap()
        .into_iter()
        .filter(|&s| tx.game.opponents(actor, s) && range::in_range(&tx.game, actor, s))
        .collect();
    let count = match work {
        Work::Embalm | Work::Eternalize => {
            let eternal = matches!(work, Work::Eternalize);
            face.mana_cost = None;
            face.mana_value = 0;
            face.colors = vec![if eternal { 2 } else { 0 }];
            if !face
                .subtypes
                .iter()
                .any(|s| s.eq_ignore_ascii_case("Zombie"))
            {
                face.subtypes.push("Zombie".to_owned());
            }
            let mut fixed = vec![Characteristic::Colors];
            if eternal {
                face.power = 4;
                face.toughness = 4;
                fixed.extend([Characteristic::Power, Characteristic::Toughness]);
            }
            face.definitions.push(Definition::CopyExcept { fixed });
            definitions::copied(&mut face)?;
            1
        }
        Work::Encore => u16::try_from(opponents.len()).map_err(|_| capacity())?,
        _ => {
            return Err(Stop::InvalidState {
                reason: "tokenAbility",
            })
        }
    };
    let start = tx.game.next_id;
    zones::create_batch(tx, actor, face, count)?;
    let ids: Vec<_> = tx
        .game
        .objects
        .iter()
        .rev()
        .filter(|o| o.token && o.id >= start && o.zone == Zone::Battlefield)
        .map(|o| o.id)
        .collect();
    match work {
        Work::Embalm => {
            for &id in &ids {
                tx.game.object_mut(id)?.status.active23.embalmed = true
            }
            tx.emit(&["702.128a", "702.128b"], "embalmed", json!({"tokens":ids}));
        }
        Work::Eternalize => tx.emit(&["702.129a"], "eternalized", json!({"tokens":ids})),
        Work::Encore if !ids.is_empty() => encore(tx, f, (&ids, &opponents))?,
        _ => {}
    }
    Ok(())
}

fn encore(tx: &mut Tx, f: &Frame, batch: (&[Id], &[Seat])) -> Result<()> {
    let (ids, opponents) = batch;
    let mut effects = Vec::new();
    for (&id, &seat) in ids.iter().zip(opponents.iter().cycle()) {
        tx.game.object_mut(id)?.status.active23.encore = Some(seat);
        effects::modify(tx, id, Modification::Grant(Keyword::Haste))?;
        effects.push(Effect::Sacrifice {
            subject: Subject::Object(id),
            player: None,
        });
    }
    let trigger = Trigger {
        teams26: None,
        target: None,
        into: None,
        condition: None,
        event: Signal::EndStep,
        itself: false,
        controlled: false,
        effects,
    };
    triggers::schedule(
        tx,
        f,
        &triggers::Instruction::Next {
            trigger,
            remember: None,
        },
    )?;
    tx.emit(
        &["702.141a"],
        "encore",
        json!({"tokens":ids,"opponents":opponents}),
    );
    Ok(())
}
