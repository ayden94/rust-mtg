//! Trusted adjudication snapshots. The input is not a player's private view.
mod action;
mod actions;
mod active23;
mod admission;
mod attachments;
mod battle23;
mod cast23;
mod casting;
mod changes;
mod choices22;
mod combat;
mod combat24;
mod construction;
mod counter23;
mod defenders;
mod definitions;
mod effects;
mod entry;
mod faces;
mod forced;
mod formats;
mod formats26;
mod growth;
mod hidden22;
mod identity22;
mod keywords;
mod layers;
mod lib22;
mod links23;
mod loop25;
mod mechanics;
mod model;
mod modes;
mod objects21;
mod origin23;
mod price23;
mod priority;
mod program;
mod random;
mod range;
mod resource22;
mod seats26;
mod settle;
mod setup;
mod shields;
mod shortcut;
mod status22;
mod team;
mod teams26;
mod traits23;
mod transaction;
mod triggers;
mod turns;
mod variant22;
mod variants;
mod view;
mod zones;

use crate::judge::{self, Receipt, Reversal};
use action::*;
use model::*;
use program::*;
use serde::Deserialize;
use serde_json::{json, Value};
use transaction::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u8,
    operation: String,
    state: Game,
    actions: Vec<Command>,
    fuel: Option<u64>,
}

impl Tx {
    fn stage(game: &Game, choices: Vec<usize>, fuel: u64) -> Self {
        Self {
            stack_cause: false,
            damage_recipient: None,
            game: game.clone(),
            links23_random: Default::default(),
            cast23: Default::default(),
            events: Vec::new(),
            choices: choices.into(),
            fuel,
            commander_checked: Default::default(),
            departed: Default::default(),
            departed_monstrous: Default::default(),
            mana_log: Vec::new(),
            mill_log: Vec::new(),
            aura_target: None,
            simultaneous_gains: None,
            deferred_departure: None,
            deferred_detach: Vec::new(),
            irreversible: false,
            disclosures: Vec::new(),
            origin23: None,
        }
    }

    fn conclude(&mut self, settled: bool) -> Result<()> {
        if !settled && self.game.outcome.is_none() && !formats26::drafting(&self.game) {
            settle::stabilize(self)?;
        }
        formats26::disclose(self);
        if !self.choices.is_empty() || !self.cast23.is_empty() {
            return Err(illegal("101.4", "unusedChoices"));
        }
        if !self.links23_random.is_empty() {
            return Err(Stop::InvalidRequest {
                reason: "unusedHideawayPermutation",
            });
        }
        self.game.validate()
    }

    fn keep(&mut self, actor: Seat, ids: &[Id], mills: &[Vec<Id>]) -> Result<()> {
        for &source in ids {
            let payer = combat24::payer(&self.game, actor, source)?;
            casting::payment_mana(self, payer, source)?;
        }
        if !ids.is_empty() {
            self.game.passed.clear();
            self.emit(&["734.1", "734.2"], "retainedMana", json!({"sources":ids}));
        }
        for cards in mills {
            casting::retain_mill(self, actor, cards)?;
        }
        if !mills.is_empty() {
            self.emit(
                &["734.1", "734.2"],
                "retainedMill",
                json!({"actor":actor,"payments":mills.len()}),
            );
        }
        if !self.game.waiting_for_turn_action() {
            self.game.priority = self.game.representative(actor);
        }
        self.game.validate()
    }

    fn restore(
        mut self,
        before: Game,
        failure: Stop,
        fuel: &mut u64,
    ) -> Receipt<Game, Event, Stop> {
        // A decision made during the next SBA pass must not undo a completed
        // exception to reversal. Retry from the last whole payment, not from
        // a partially settled batch (or the original, pre-mill library).
        let mut checkpoint = self.game.clone();
        let paid = self.events.len();
        let result = settle::stabilize(&mut self).and_then(|()| self.game.validate());
        *fuel = self.fuel;
        match result {
            Ok(()) => Receipt {
                state: self.game,
                events: self.events,
                failure: Some(failure),
            },
            Err(stop) => {
                self.events.truncate(paid);
                if checkpoint.variant == Variant::Commander {
                    checkpoint.pending_commanders = checkpoint
                        .objects
                        .iter()
                        .filter(|o| {
                            o.id >= before.next_id
                                && o.commander
                                && matches!(o.zone, Zone::Graveyard | Zone::Exile)
                        })
                        .map(|o| o.id)
                        .collect();
                }
                Receipt {
                    state: checkpoint,
                    events: self.events,
                    failure: Some(stop),
                }
            }
        }
    }
}

enum Execution {
    Native,
    Witness,
    Intervention,
}

fn execute_action(
    before: Game,
    command: Command,
    fuel: &mut u64,
    execution: Execution,
) -> Receipt<Game, Event, Stop> {
    let Command {
        cast23,
        marker,
        action,
        actor,
        choices,
        keep_mana,
        links23_random,
    } = command;
    let paying = matches!(
        action,
        Action::Cast { .. }
            | Action::Play { .. }
            | Action::Activate { .. }
            | Action::Origin23 { .. }
            | Action::Attack { .. }
            | Action::Block { .. }
    ) || matches!(&action, Action::Face { instruction }
            if matches!(**instruction, faces::Instruction::TurnUpPaid { .. }));
    let mut tx = Tx::stage(&before, choices, *fuel);
    tx.links23_random = links23_random.into();
    tx.cast23 = cast23.into();
    // A loop returns a stable checkpoint, a draw, or a fully settled native
    // intervention. Its events are a receipt, not new input to another SBA
    // pass. The wrapper's own queues and resulting state still need validation.
    let settled = matches!(action, Action::Loop25 { .. });
    let proposal = seats26::choose_stack(&mut tx, actor, (marker, &action))
        .and_then(|()| priority::apply(&mut tx, actor, action));
    let reversible_payment = paying && matches!(proposal, Err(Stop::Illegal { .. }));
    let decision = proposal.and_then(|()| tx.conclude(settled));
    *fuel = tx.fuel;
    // A replayed board cannot record what a player learned in a speculative
    // branch. Inspect the transaction before failure or success discards it.
    if (matches!(execution, Execution::Witness)
        || matches!(execution, Execution::Intervention) && decision.is_err())
        && (tx.irreversible
            || !tx.disclosures.is_empty()
            || tx.events.iter().any(shortcut::unpredictable)
            || matches!(&decision, Err(Stop::ChoiceRequired { shown, .. }) if !shown.is_empty()))
    {
        return judge::finish(before, Err(unsupported("733.2a", "unpredictableShortcut")));
    }
    match decision {
        Ok(()) => judge::finish(before, Ok((tx.game, tx.events))),
        Err(error @ Stop::Illegal { .. }) if reversible_payment => {
            // Only replay independent tap sources and completed mill batches.
            // No speculative stack frame, cost trigger or identity survives.
            let keep: Vec<_> = tx
                .mana_log
                .iter()
                .copied()
                .filter(|id| keep_mana.contains(id))
                .collect();
            let independent =
                keep.len() == keep_mana.len() && keep_mana.iter().all(|id| keep.contains(id));
            let mills = &tx.mill_log;
            let decision = judge::reversal(
                tx.irreversible && mills.is_empty(),
                !keep_mana.is_empty(),
                independent,
            );
            let (ids, failure) = match decision {
                Reversal::Restore => (&[][..], error),
                Reversal::Retain => (keep.as_slice(), error),
                Reversal::Unavailable => (
                    &[][..],
                    Stop::Indeterminate {
                        rule: "734.1",
                        reason: "unavailableReversal",
                    },
                ),
            };
            if ids.is_empty() && mills.is_empty() {
                return judge::finish(before, Err(failure));
            }
            let mut retained = Tx::stage(&before, tx.choices.into(), *fuel);
            if let Err(stop) = seats26::restore_focus(&mut retained.game, &tx.game) {
                return judge::finish(before, Err(stop));
            }
            if let Err(stop) = retained.keep(actor, ids, mills) {
                *fuel = retained.fuel;
                return judge::finish(before, Err(stop));
            }
            retained.restore(before, failure, fuel)
        }
        Err(stop) => judge::finish(before, Err(stop)),
    }
}

fn adjudicate(request: Request) -> Result<Value> {
    let mut game = request.state;
    if game.teams26.is_some() && game.outcome.is_some() {
        return Err(Stop::InvalidState {
            reason: "sharedTerminalInput",
        });
    }
    game.admit()?;
    let mut fuel = request.fuel.unwrap_or(4096);
    let mut events = Vec::new();
    let mut committed = 0usize;
    let mut result = None;
    for (index, mut command) in request.actions.into_iter().enumerate() {
        let mut restart = None;
        // Imported snapshots may still have SBAs or pending triggers. Settle
        // before the first priority action, outside that action's rollback.
        // A resolver instruction, automatic turn action or concession is
        // not itself a grant of priority.
        if index == 0
            && !formats26::drafting(&game)
            && game.outcome.is_none()
            && (!game.waiting_for_turn_action() || seats26::melee(&game))
            && (!game.pending_commanders.is_empty()
                || matches!(
                    command.action,
                    Action::Pass {}
                        | Action::PassWithCast { .. }
                        | Action::Origin23 { .. }
                        | Action::Loop25 { .. }
                        | Action::PlanarRoll { .. }
                        | Action::RevealAgenda { .. }
                        | Action::Cast { .. }
                        | Action::Play { .. }
                        | Action::Face { .. }
                        | Action::Activate { .. }
                        | Action::Mana { .. }
                        | Action::PlayLand { .. }
                ))
        {
            let supplied_choices = command.choices.len();
            let mut initial = Tx::stage(&game, std::mem::take(&mut command.choices), fuel);
            let settled = settle::stabilize(&mut initial);
            fuel = initial.fuel;
            if let Err(stop) = settled {
                result = Some(json!(stop));
                break;
            }
            formats26::disclose(&mut initial);
            if initial.choices.len() < supplied_choices {
                restart = Some(game);
            }
            command.choices = initial.choices.into();
            game = initial.game;
            events.extend(initial.events);
        }
        if game.outcome.is_some() {
            break;
        }
        let receipt = execute_action(game, command, &mut fuel, Execution::Native);
        game = receipt.state;
        events.extend(receipt.events);
        if let Some(stop) = receipt.failure {
            if game.pending_commanders.is_empty()
                && matches!(stop, Stop::ChoiceRequired { .. } | Stop::Suspended { .. })
            {
                if let Some(checkpoint) = restart {
                    // The caller retries the complete command with the
                    // original choice prefix, including any pre-priority SBA.
                    game = checkpoint;
                    events.clear();
                }
            }
            result = Some(json!(stop));
            break;
        }
        committed += 1;
        if game.outcome.is_some() {
            break;
        }
    }
    let mut response = result.unwrap_or_else(
        || json!({"status":if game.outcome.is_some() { "gameOver" } else { "applied" }}),
    );
    response["evaluated"] = json!(layers::evaluate(&game)?);
    response["state"] = json!(game);
    response["events"] = json!(events);
    response["committed"] = json!(committed);
    response["remainingFuel"] = json!(fuel);
    Ok(response)
}

pub(super) fn execute(input: Value) -> std::result::Result<Value, Value> {
    match input["operation"].as_str() {
        Some("growthShortcut") => return growth::execute(input),
        Some("range") => return range::execute(input),
        Some("variant") => return formats::execute(input),
        Some("characteristics") => return characteristics(&input),
        Some("deck") => return construction::execute(input),
        Some("forcedLoop") => return forced::execute(input),
        Some("team") => return team::execute(input),
        Some("setup") => return setup::execute(input),
        Some("view") => return view::execute(input),
        Some("shortcut") => return shortcut::execute(input),
        _ => {}
    }
    let request: Request = super::json_input::typed_request(&input)
        .map_err(|e| json!({"version":8,"status":"invalidRequest","reason":e.to_string()}))?;
    if request.version != 8 || request.operation != "adjudicate" || request.actions.len() > 1024 {
        return Err(json!({"version":8,"status":"invalidRequest","reason":"operationOrSize"}));
    }
    let mut response = adjudicate(request).unwrap_or_else(|stop| json!(stop));
    response["version"] = json!(8);
    response["edition"] = json!("2026-11-06");
    if matches!(
        response["status"].as_str(),
        Some("illegal" | "invalidState" | "invalidRequest")
    ) {
        Err(response)
    } else {
        Ok(response)
    }
}

fn characteristics(input: &Value) -> std::result::Result<Value, Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Query {
        version: u8,
        operation: String,
        state: Game,
        object: Id,
    }
    let invalid = || json!({"version":8,"status":"invalidRequest"});
    let query: Query = super::json_input::typed_request(input).map_err(|_| invalid())?;
    if query.version != 8 || query.operation != "characteristics" {
        return Err(invalid());
    }
    let mut result = match query
        .state
        .validate()
        .and_then(|()| definitions::inspect(&query.state, query.object))
    {
        Ok(face)
            if query
                .state
                .object(query.object)
                .is_ok_and(|o| o.split.is_some()) =>
        {
            let mut result = json!({"status":"applied","object":query.object,"face":face,
                "rules":["709.3b","709.4","709.4a","709.4b","709.4c"]});
            if let Ok(card) = query.state.object(query.object) {
                objects21::describe(card, &mut result["face"], |f| json!(f));
            }
            result
        }
        Ok(face) => {
            json!({"status":"applied","object":query.object,"face":face,"rules":["604.3","613.1"]})
        }
        Err(stop) => json!(stop),
    };
    result["version"] = json!(8);
    result["edition"] = json!("2026-11-06");
    match result["status"].as_str() {
        Some("illegal" | "invalidState" | "invalidRequest") => Err(result),
        _ => Ok(result),
    }
}
