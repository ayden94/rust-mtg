use super::*;

mod events;
use events::enqueue;
pub(super) use events::{observe, spell_haunt};
mod library;
mod permanent;
pub(super) use library::dredge;
pub(super) use permanent::{bestow_face, pair_cleanup};

mod profile;
pub(super) use profile::{validate, Instruction, Link, Profile, Token};

fn move_to(tx: &mut Tx, id: Id, zone: Zone) -> Result<Id> {
    let player = tx.game.object(id)?.owner;
    zones::relocate(
        tx,
        Movement {
            id,
            zone,
            player,
            bottom: false,
        },
    )
}

pub(super) fn resolve(tx: &mut Tx, frame: &Frame, what: &Instruction) -> Result<()> {
    if frame.source == 0 || frame.spell {
        return Err(unsupported("603.3", "links23TriggerSource"));
    }
    use Instruction::*;
    match what {
        Haunt => {
            if !frame.related_components.is_empty() {
                return Err(unsupported("702.55b", "multipleHauntSuccessors"));
            }
            if let (Some(old), Some(Target::Object(host))) = (
                frame.related,
                effects::subject(&tx.game, frame, &Subject::Target(0))?,
            ) {
                if tx
                    .game
                    .objects
                    .iter()
                    .any(|o| o.id == old && o.zone == Zone::Graveyard && !o.token)
                {
                    let fresh = move_to(tx, old, Zone::Exile)?;
                    tx.game.object_mut(fresh)?.status.links23 = Some(Link::Haunted { host });
                }
            }
        }
        Recover {
            required,
            generic,
            life,
        } => {
            if !tx
                .game
                .objects
                .iter()
                .any(|o| o.id == frame.source && o.zone == Zone::Graveyard)
            {
                return Ok(());
            }
            let player = tx.game.player(frame.controller)?;
            let pool = player.mana;
            let can = crate::judge_links23::can_pay(&pool, required, *generic)
                && (*life == 0
                    || !tx.game.pool_has(frame.controller, |p| p.cant_lose_life)?
                        && i128::from(player.life) >= i128::from(*life));
            let paid = can
                && tx.choose(
                    frame.controller,
                    "702.59a",
                    vec![json!("exile"), json!("pay")],
                )? == 1;
            if paid {
                let mut payment = *required;
                for _ in 0..*generic {
                    tx.spend()?;
                    let lanes: Vec<_> = (0..pool.len()).filter(|&i| payment[i] < pool[i]).collect();
                    let lane = tx.choose(
                        frame.controller,
                        "702.59a",
                        lanes.iter().map(|i| json!(i)).collect(),
                    )?;
                    payment[lanes[lane]] += 1;
                }
                casting::pay(
                    tx,
                    frame.into(),
                    &Cost {
                        required: *required,
                        generic: *generic,
                        life: *life,
                        ..Cost::default()
                    },
                    &Proposal {
                        payment,
                        ..Proposal::default()
                    },
                )?;
            }
            move_to(
                tx,
                frame.source,
                if paid { Zone::Hand } else { Zone::Exile },
            )?;
        }
        Champion { slot, selector } => permanent::champion(tx, frame, *slot, selector)?,
        ReturnChampion { slot } => {
            let ids: Vec<_> = tx
                .game
                .objects
                .iter()
                .filter(|o| {
                    o.zone == Zone::Exile
                        && o.status.links23
                            == Some(Link::Championed {
                                source: frame.source,
                                slot: *slot,
                            })
                })
                .map(|o| o.id)
                .collect();
            for id in ids {
                move_to(tx, id, Zone::Battlefield)?;
            }
        }
        Hideaway { count } => library::hideaway(tx, frame, *count)?,
        Equipment { token } => permanent::equip(tx, frame, *token)?,
        Soulbond { entrant } => permanent::pair(tx, frame, *entrant)?,
        Exploit => permanent::exploit(tx, frame)?,
    }
    Ok(())
}
