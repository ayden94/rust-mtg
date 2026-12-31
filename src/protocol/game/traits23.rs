use super::*;
use serde::Serialize;
use std::collections::BTreeSet;
mod clock;
mod costs;
mod phasing;
pub(super) use phasing::phase;
mod special;
pub(super) use clock::{advance_speed, day_check, lost_life, solve, Cycle};
pub(super) use costs::{pay_teamwork, power_price};
pub(super) use special::{agendas, perform, reveal_departing, Special};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Profile {
    pub hidden_agenda: bool,
    pub companion_max_mana: Option<u64>,
    pub daybound: bool,
    pub nightbound: bool,
    pub to_solve: Option<triggers::Condition>,
    pub power_up: Vec<usize>,
    pub teamwork: Option<u64>,
    pub teamwork_effects: Vec<Effect>,
    pub teamwork_target: Option<TargetKind>,
    pub agenda_grants: Vec<Keyword>,
    pub phasing: bool,
    pub absorb: Vec<u64>,
    pub umbra_armor: bool,
    pub ascend: bool,
    pub living_metal: bool,
    pub space_sculptor: bool,
    pub start_your_engines: bool,
    pub infinity: Vec<Keyword>,
    pub solved: Vec<Keyword>,
    pub solved_abilities: Vec<Ability>,
    pub solved_triggers: Vec<Trigger>,
    pub max_speed: Vec<Keyword>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Status {
    pub chosen_name: Option<String>,
    pub entered_turn: Option<u64>,
    pub used_power: BTreeSet<usize>,
    phased_under: Option<Seat>,
    pub sector: Option<Sector>,
    solved: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Sector {
    Alpha,
    Beta,
    Gamma,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct PlayerTraits {
    companion: Option<Id>,
    pub blessing: bool,
    pub speed: u8,
    pub speed_trigger_turn: Option<u64>,
}

pub(super) fn phased_out(o: &Object) -> bool {
    o.status
        .traits23
        .as_ref()
        .is_some_and(|s| s.phased_under.is_some())
}

pub(super) fn project(game: &Game, o: &mut Object, types: bool) -> Result<()> {
    let Some(p) = &o.front.traits23 else {
        return Ok(());
    };
    if o.zone != Zone::Battlefield {
        return Ok(());
    }
    if types {
        if p.living_metal && o.controller.is_some_and(|s| game.active_player(s)) {
            for k in [Kind::Artifact, Kind::Creature] {
                if !o.front.types.contains(&k) {
                    o.front.types.push(k);
                }
            }
        }
        return Ok(());
    }
    let max = game
        .player(o.controller.unwrap_or(o.owner))?
        .traits23
        .as_ref()
        .is_some_and(|s| s.speed == 4);
    if o.status.traits23.as_ref().is_some_and(|s| s.solved) {
        o.front.abilities.extend_from_slice(&p.solved_abilities);
        o.front.triggers.extend_from_slice(&p.solved_triggers);
    }
    if let Some(condition) = &p.to_solve {
        if o.status.traits23.as_ref().is_none_or(|s| !s.solved) {
            o.front.triggers.push(Trigger {
                teams26: None,
                target: None,
                into: None,
                condition: Some(condition.clone()),
                event: Signal::EndStep,
                itself: false,
                controlled: true,
                effects: vec![Effect::SolveCase {}],
            });
        }
    }
    for (enabled, grants) in [
        (o.status.harnessed, &p.infinity),
        (max, &p.max_speed),
        (
            o.status.traits23.as_ref().is_some_and(|s| s.solved),
            &p.solved,
        ),
    ] {
        if enabled {
            for &k in grants {
                if !o.front.keywords.contains(&k) {
                    o.front.keywords.push(k);
                }
            }
        }
    }
    Ok(())
}

pub(super) fn ascend(tx: &mut Tx, seat: Seat, count: usize) -> Result<bool> {
    let p = tx.game.player_mut(seat)?;
    let old = p.traits23.as_ref().is_some_and(|s| s.blessing);
    if !old && crate::judge_traits23::blessing(old, true, count) {
        p.traits23
            .get_or_insert_with(PlayerTraits::default)
            .blessing = true;
        tx.emit(&["702.131"], "citysBlessing", json!({"player":seat}));
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn permanent_ascend(tx: &mut Tx, field: &[Object]) -> Result<bool> {
    let mut changed = false;
    for seat in tx.game.apnap() {
        let mut count = 0;
        let mut ascend_present = false;
        for o in field.iter().filter(|o| o.controller == Some(seat)) {
            count += 1;
            ascend_present |= o.front.traits23.as_ref().is_some_and(|p| p.ascend);
        }
        if ascend_present {
            changed |= ascend(tx, seat, count)?;
        }
    }
    Ok(changed)
}

pub(super) fn designations(tx: &mut Tx, field: &[Object]) -> Result<bool> {
    if day_check(tx, field)? {
        return Ok(true);
    }
    let mut changed = permanent_ascend(tx, field)?;
    let order = tx.game.apnap();
    let mut sculptors = BTreeSet::new();
    for &seat in &order {
        let controlled = || field.iter().filter(|o| o.controller == Some(seat));
        let profiles = || controlled().filter_map(|o| o.front.traits23.as_ref());
        if profiles().any(|p| p.start_your_engines) {
            let state = tx
                .game
                .player_mut(seat)?
                .traits23
                .get_or_insert_with(PlayerTraits::default);
            if state.speed == 0 {
                state.speed = 1;
                changed = true;
                tx.emit(&["702.179a"], "speedStarted", json!({"player":seat}));
            }
        }
        if profiles().any(|p| p.space_sculptor) {
            sculptors.insert(seat);
        }
    }
    if sculptors.is_empty() {
        if seats26::all_stacks(&tx.game)
            .chain(&tx.game.waiting)
            .any(|f| {
                !f.spell
                    && f.last_known.as_ref().is_some_and(|face| {
                        face.traits23.as_ref().is_some_and(|p| p.space_sculptor)
                    })
            })
        {
            return Ok(changed);
        }
        for o in &mut tx.game.objects {
            if let Some(s) = &mut o.status.traits23 {
                changed |= s.sector.take().is_some();
            }
        }
    } else {
        for controls in [false, true] {
            for &seat in &order {
                if sculptors.contains(&seat) != controls {
                    continue;
                }
                for o in field.iter().filter(|o| {
                    o.controller == Some(seat)
                        && o.front.types.contains(&Kind::Creature)
                        && o.status
                            .traits23
                            .as_ref()
                            .is_none_or(|s| s.sector.is_none())
                }) {
                    let sectors = [Sector::Alpha, Sector::Beta, Sector::Gamma];
                    let i = tx.choose(
                        seat,
                        "702.158c",
                        sectors
                            .iter()
                            .map(|s| json!({"object":o.id,"sector":s}))
                            .collect(),
                    )?;
                    tx.game
                        .object_mut(o.id)?
                        .status
                        .traits23
                        .get_or_insert_with(Status::default)
                        .sector = Some(sectors[i]);
                    tx.emit(
                        &["704.5u", "702.158c"],
                        "sectorChosen",
                        json!({"object":o.id,"sector":sectors[i]}),
                    );
                    changed = true;
                }
            }
        }
    }
    Ok(changed)
}
