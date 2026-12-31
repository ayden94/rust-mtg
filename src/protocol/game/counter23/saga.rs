use super::*;
use observe::Triggered;

fn chapters(o: &Object) -> Option<&[Vec<Effect>]> {
    o.front.counter23.iter().find_map(|p| match p {
        Profile::ReadAhead { chapters } => Some(chapters.as_slice()),
        _ => None,
    })
}

pub(in crate::protocol::game) fn finished(game: &Game, o: &Object) -> Result<bool> {
    let list =
        chapters(o).ok_or_else(|| unsupported("704.5s", "chapterAbilitiesNotRepresented"))?;
    if list.is_empty() {
        return Err(Stop::InvalidState {
            reason: "readAheadChapters",
        });
    }
    Ok(
        o.status.counter23.lore >= u64::try_from(list.len()).map_err(|_| capacity())?
            && !game
                .waiting
                .iter()
                .chain(seats26::all_stacks(game))
                .any(|f| f.source == o.id && matches!(f.counter23, Some(Pending::Chapter(_)))),
    )
}

pub(in crate::protocol::game) fn main_phase(tx: &mut Tx) -> Result<()> {
    for o in layers::evaluate(&tx.game)? {
        if o.controller.is_some_and(|s| tx.game.active_player(s))
            && chapters(&o).is_some()
            && o.front.subtypes.iter().any(|s| s == "Saga")
        {
            tx.emit(&["715.3c"], "chapterAdvanced", json!({"object":o.id}));
            place(tx, &o, (Change::Lore, 1))?;
        }
    }
    Ok(())
}

pub(in crate::protocol::game) fn lore(tx: &mut Tx, id: Id, counts: (u64, u64)) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let Some(o) = field.iter().find(|o| o.id == id) else {
        return Ok(());
    };
    let Some(list) = chapters(o) else {
        return Ok(());
    };
    let entry = o.status.counter23.entered == Some(tx.game.turn);
    for (i, effects) in list.iter().enumerate() {
        tx.spend()?;
        let number = u64::try_from(i + 1).map_err(|_| capacity())?;
        if kernel::chapter(counts.0, counts.1, number, entry) {
            Triggered {
                pending: Pending::Chapter(number),
                related: None,
                effects: effects.clone(),
                rule: "702.155a",
            }
            .enqueue(tx, o)?;
        }
    }
    Ok(())
}
