use super::*;
use serde::Serialize;
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Vote {
        start: Seat,
        options: Vec<VoteOption>,
        #[serde(default)]
        extra: Vec<ExtraVotes>,
        #[serde(default)]
        tie: Vec<Effect>,
    },
    Villainous {
        players: Vec<Choice>,
    },
    TimeTravel {
        subject: Subject,
    },
    EmpowerJace {
        subject: Subject,
        count: u64,
    },
    Reveal {
        card: Subject,
        viewer: Option<Seat>,
        #[serde(default)]
        during: Vec<Effect>,
    },
}

impl Instruction {
    pub(super) fn contains_division(&self) -> bool {
        use super::admission::contains_division;
        match self {
            Self::Vote { options, tie, .. } => {
                contains_division(tie) || options.iter().any(|o| contains_division(&o.effects))
            }
            Self::Villainous { players } => players
                .iter()
                .any(|p| p.branches.iter().any(|branch| contains_division(branch))),
            Self::Reveal { during, .. } => contains_division(during),
            Self::TimeTravel { .. } | Self::EmpowerJace { .. } => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
enum Ballot {
    Label(String),
    Object(Id),
    Number(i64),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoteOption {
    choice: Ballot,
    #[serde(default)]
    effects: Vec<Effect>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtraVotes {
    player: Seat,
    count: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    player: Seat,
    #[serde(default)]
    additional: u8,
    branches: [Vec<Effect>; 2],
}

pub(super) fn apply(
    tx: &mut Tx,
    frame: &Frame,
    instruction: &Instruction,
    mut run: impl FnMut(&mut Tx, &[Effect]) -> Result<()>,
) -> Result<()> {
    if tx.game.range.is_some() {
        return Err(unsupported("801.2", "choiceProgramRange"));
    }
    match instruction {
        Instruction::Vote {
            start,
            options,
            extra,
            tie,
        } => {
            let winner = vote(tx, *start, options, extra)?;
            run(tx, winner.map_or(tie.as_slice(), |i| &options[i].effects))
        }
        Instruction::Villainous { players } => {
            let mut seen = HashSet::new();
            for choice in players {
                if !tx.game.live(choice.player) || !seen.insert(choice.player) {
                    return Err(illegal("701.55d", "invalidChoosers"));
                }
            }
            let mut participants = tx.game.apnap();
            participants.retain(|p| seen.contains(p));
            while let Some(p) = tx.next_decision(&mut participants, "805.6")? {
                if let Some(choice) = players.iter().find(|c| c.player == p) {
                    for _ in 0..=choice.additional {
                        if !tx.game.live(p) || tx.game.outcome.is_some() {
                            break;
                        }
                        tx.spend()?;
                        let pick = tx.choose(p, "701.55a", vec![json!("A"), json!("B")])?;
                        tx.emit(
                            &["701.55a", "701.55b", "701.55c", "701.55d"],
                            "villainousChoice",
                            json!({"player":p,"branch":pick}),
                        );
                        run(tx, &choice.branches[pick])?;
                    }
                }
                if tx.game.outcome.is_some() {
                    break;
                }
                participants.retain(|&seat| tx.game.live(seat));
            }
            Ok(())
        }
        Instruction::Reveal {
            card,
            viewer,
            during,
        } => {
            if viewer.is_some_and(|p| !tx.game.live(p)) {
                return Err(illegal("701.20e", "invalidViewer"));
            }
            let mark = tx.disclosures.len();
            if let Some(Target::Object(id)) = effects::subject(&tx.game, frame, card)? {
                disclose(tx, frame.controller, id, *viewer)?;
                tx.disclosures.push((id, *viewer));
            }
            let outcome = run(tx, during);
            tx.disclosures.truncate(mark);
            outcome
        }
        Instruction::TimeTravel { subject } | Instruction::EmpowerJace { subject, .. } => {
            let Some(Target::Player(p)) = effects::subject(&tx.game, frame, subject)? else {
                return Ok(());
            };
            if let Instruction::EmpowerJace { count, .. } = instruction {
                empower(tx, p, *count, run)
            } else {
                travel(tx, frame, p)
            }
        }
    }
}

fn vote(
    tx: &mut Tx,
    start: Seat,
    options: &[VoteOption],
    extra: &[ExtraVotes],
) -> Result<Option<usize>> {
    let mut order = tx.game.apnap();
    let first = order
        .iter()
        .position(|&p| p == start)
        .ok_or_else(|| illegal("701.38a", "invalidFirstVoter"))?;
    order.rotate_left(first);
    if options.len() > 64
        || extra.iter().map(|e| usize::from(e.count)).sum::<usize>() + order.len() > 64
    {
        return Err(capacity());
    }
    let mut names = HashSet::new();
    if options.is_empty()
        || options.iter().any(|o| {
            !names.insert(&o.choice)
                || matches!(o.choice, Ballot::Object(id) if tx.game.object(id).is_err())
        })
    {
        return Err(illegal("701.38b", "invalidVoteOptions"));
    }
    let mut voters = HashSet::new();
    if extra
        .iter()
        .any(|e| !tx.game.live(e.player) || !voters.insert(e.player))
    {
        return Err(illegal("701.38d", "invalidExtraVotes"));
    }
    let mut totals = vec![0usize; options.len()];
    let mut history = Vec::new();
    for p in order {
        let mut choices = Vec::new();
        for _ in 0..=extra.iter().find(|e| e.player == p).map_or(0, |e| e.count) {
            tx.spend()?;
            let answers = options
                .iter()
                .map(|o| json!({"choice":o.choice,"ballots":history}))
                .collect();
            let i = tx.choose(p, "701.38a", answers)?;
            totals[i] += 1;
            choices.push(&options[i].choice);
        }
        let ballot = json!({"player":p,"choices":choices});
        history.push(ballot.clone());
        tx.emit(
            &["701.38a", "701.38b", "701.38c", "701.38d"],
            "voted",
            ballot,
        );
        let field = layers::evaluate(&tx.game)?;
        settle::observe(
            tx,
            &field,
            Occurrence {
                event: Signal::Voted,
                actor: p,
                object: None,
                related: None,
            },
        )?;
    }
    let max = totals.iter().max();
    let mut plurality = totals
        .iter()
        .enumerate()
        .filter(|(_, n)| Some(*n) == max)
        .map(|(i, _)| i);
    let first = plurality.next();
    let winner = first.filter(|_| plurality.next().is_none());
    tx.emit(
        &["701.38a"],
        "voteResult",
        json!({"totals":totals,"winner":winner}),
    );
    Ok(winner)
}

fn travel(tx: &mut Tx, frame: &Frame, player: Seat) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let mut selected = Vec::new();
    let mut additions = Vec::new();
    let mut removals = Vec::new();
    for i in 0..tx.game.objects.len() {
        tx.spend()?;
        let o = &tx.game.objects[i];
        let id = o.id;
        if !crate::judge_choices22::time_candidate(
            o.status.time,
            field
                .iter()
                .any(|c| c.id == id && c.controller == Some(player)),
            o.zone == Zone::Exile && !o.token && o.owner == player && !o.status.face_down,
            o.front.keywords.contains(&Keyword::Suspend) || origin23::suspended(o),
        ) {
            continue;
        }
        match tx.choose(
            player,
            "701.56a",
            vec![json!({"skip":id}), json!({"add":id}), json!({"remove":id})],
        )? {
            0 => continue,
            1 => additions.push(Adjustment {
                source: (frame.source != 0).then_some(frame.source),
                face: frame.last_known.as_deref().cloned(),
                controller: frame.controller,
                target: Target::Object(id),
                kind: Change::Time,
                amount: 1,
                combat: false,
            }),
            _ => removals.push(id),
        }
        selected.push(id);
    }
    for id in removals {
        if tx.game.object(id)?.zone == Zone::Exile {
            origin23::tick(tx, id)?;
        } else {
            counter23::remove_time(tx, id)?;
        }
    }
    changes::simultaneous(tx, additions)?;
    tx.emit(
        &["701.56a", "702.62b"],
        "timeTravel",
        json!({"player":player,"selected":selected}),
    );
    Ok(())
}

fn jaces(tx: &Tx, p: Seat) -> Result<Vec<Id>> {
    Ok(layers::evaluate(&tx.game)?
        .into_iter()
        .filter(|o| {
            o.token
                && o.controller == Some(p)
                && o.front.types.contains(&Kind::Planeswalker)
                && o.front.subtypes.iter().any(|s| s == "Jace")
        })
        .map(|o| o.id)
        .collect())
}

fn empower(
    tx: &mut Tx,
    player: Seat,
    count: u64,
    mut run: impl FnMut(&mut Tx, &[Effect]) -> Result<()>,
) -> Result<()> {
    let mut tokens = jaces(tx, player)?;
    if tokens.is_empty() {
        let loyalty = |debit, effect| Ability {
            loyalty_debit: Some(debit),
            cost: Some(Cost::default()),
            effects: vec![effect],
            ..Ability::default()
        };
        zones::create(
            tx,
            player,
            Face {
                name: "Jace Token".into(),
                types: vec![Kind::Planeswalker],
                subtypes: vec!["Jace".into()],
                colors: vec![1],
                abilities: vec![
                    loyalty(
                        1,
                        Effect::Surveil {
                            subject: Subject::Controller,
                            count: 1,
                        },
                    ),
                    loyalty(
                        3,
                        Effect::Change {
                            subject: Subject::Controller,
                            kind: Change::Draw,
                            amount: 1,
                        },
                    ),
                ],
                ..Face::default()
            },
        )?;
        tokens = jaces(tx, player)?;
    }
    if !tokens.is_empty() {
        let id = tokens[tx.choose(
            player,
            "701.71a",
            tokens.iter().map(|id| json!(id)).collect(),
        )?];
        run(
            tx,
            &[Effect::Change {
                subject: Subject::Object(id),
                kind: Change::Loyalty,
                amount: count,
            }],
        )?;
        tx.emit(
            &["701.71a"],
            "empowerJace",
            json!({"player":player,"object":id,"count":count}),
        );
    }
    Ok(())
}

pub(super) fn disclose(tx: &mut Tx, player: Seat, id: Id, viewer: Option<Seat>) -> Result<()> {
    if tx.game.object(id)?.token {
        return Err(illegal("701.20a", "notCard"));
    }
    tx.irreversible = true;
    if let Some(p) = viewer {
        tx.emit(&["701.20e"], "look", json!({"object":id,"viewer":p}));
    } else {
        tx.emit(
            &["701.20a", "701.20b", "701.20c"],
            "reveal",
            json!({"object":id,"player":player}),
        );
        observe_reveal(tx, player, id)?;
    }
    Ok(())
}

pub(super) fn observe_reveal(tx: &mut Tx, player: Seat, id: Id) -> Result<()> {
    let before = tx.game.waiting.len();
    let field = layers::evaluate(&tx.game)?;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event: Signal::Revealed,
            actor: player,
            object: Some(id),
            related: Some(id),
        },
    )?;
    for f in &mut tx.game.waiting[before..] {
        f.revealed.push(id);
    }
    Ok(())
}

pub(super) fn public(game: &Game, id: Id) -> bool {
    game.objects.iter().any(|o| {
        o.id == id
            && o.zone == Zone::Hand
            && game.step == Step::Upkeep
            && o.status
                .active23
                .forecast
                .values()
                .any(|&turn| turn == game.turn)
    }) || game
        .stack
        .iter()
        .chain(&game.waiting)
        .any(|f| f.revealed.contains(&id))
}

pub(super) fn shown(tx: &Tx, actor: Seat) -> Vec<Value> {
    let ids: HashSet<_> = tx
        .game
        .stack
        .iter()
        .chain(&tx.game.waiting)
        .flat_map(|f| f.revealed.iter().copied())
        .chain(
            tx.disclosures
                .iter()
                .filter_map(|&(id, viewer)| viewer.is_none_or(|p| p == actor).then_some(id)),
        )
        .collect();
    if ids.is_empty() {
        return Vec::new();
    }
    tx.game.objects.iter().filter(|o| ids.contains(&o.id)).map(|o|
        json!({"object":o.id,"front":view::face(&o.front),"back":o.back.as_ref().map(view::face)})).collect()
}

pub(super) fn reordered(tx: &mut Tx, id: Id) -> Result<Id> {
    if !public(&tx.game, id) && !tx.disclosures.iter().any(|(shown, _)| *shown == id) {
        return Ok(id);
    }
    let fresh = tx.game.allocate()?;
    let o = tx.game.object_mut(id)?;
    o.id = fresh;
    o.status = Permanent::default();
    tx.emit(
        &["701.20d"],
        "revealEndedByReorder",
        json!({"oldId":id,"newId":fresh}),
    );
    Ok(fresh)
}
