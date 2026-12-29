use crate::life::Player;
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub enum Step {
    Untap,
    Upkeep,
    Draw,
    PrecombatMain,
    BeginningCombat,
    DeclareAttackers,
    EndCombat,
    PostcombatMain,
    EndStep,
    Cleanup,
}

pub open spec fn successor(current: Step, first_turn: bool) -> Step {
    match current {
        Step::Untap => Step::Upkeep,
        Step::Upkeep => if first_turn { Step::PrecombatMain } else { Step::Draw },
        Step::Draw => Step::PrecombatMain,
        Step::PrecombatMain => Step::BeginningCombat,
        Step::BeginningCombat => Step::DeclareAttackers,
        Step::DeclareAttackers => Step::EndCombat,
        Step::EndCombat => Step::PostcombatMain,
        Step::PostcombatMain => Step::EndStep,
        Step::EndStep => Step::Cleanup,
        Step::Cleanup => Step::Untap,
    }
}

pub fn next_step(current: Step, first_turn: bool) -> (next: Step)
    ensures next == successor(current, first_turn),
{
    match current {
        Step::Untap => Step::Upkeep,
        Step::Upkeep if first_turn => Step::PrecombatMain,
        Step::Upkeep => Step::Draw,
        Step::Draw => Step::PrecombatMain,
        Step::PrecombatMain => Step::BeginningCombat,
        Step::BeginningCombat => Step::DeclareAttackers,
        Step::DeclareAttackers => Step::EndCombat,
        Step::EndCombat => Step::PostcombatMain,
        Step::PostcombatMain => Step::EndStep,
        Step::EndStep => Step::Cleanup,
        Step::Cleanup => Step::Untap,
    }
}

pub enum Pass {
    HandOff(Player),
    Resolve,
    Advance,
}

pub fn pass(holder: Player, prior_pass: bool, stack_empty: bool) -> (decision: Pass)
    ensures
        !prior_pass && holder == Player::One ==> decision == Pass::HandOff(Player::Two),
        !prior_pass && holder == Player::Two ==> decision == Pass::HandOff(Player::One),
        prior_pass && stack_empty ==> decision == Pass::Advance,
        prior_pass && !stack_empty ==> decision == Pass::Resolve,
{
    if !prior_pass {
        Pass::HandOff(match holder {
            Player::One => Player::Two,
            Player::Two => Player::One,
        })
    } else if stack_empty {
        Pass::Advance
    } else {
        Pass::Resolve
    }
}

pub enum Outcome {
    Winner(Player),
    Draw,
}

pub fn settle_losses(one_loses: bool, two_loses: bool) -> (outcome: Option<Outcome>)
    ensures
        one_loses && two_loses ==> outcome == Some(Outcome::Draw),
        one_loses && !two_loses ==> outcome == Some(Outcome::Winner(Player::Two)),
        !one_loses && two_loses ==> outcome == Some(Outcome::Winner(Player::One)),
        !one_loses && !two_loses ==> outcome == None,
{
    match (one_loses, two_loses) {
        (true, true) => Some(Outcome::Draw),
        (true, false) => Some(Outcome::Winner(Player::Two)),
        (false, true) => Some(Outcome::Winner(Player::One)),
        (false, false) => None,
    }
}

pub open spec fn total_view(values: Seq<u64>) -> int {
    values[0] as int + values[1] as int + values[2] as int
        + values[3] as int + values[4] as int + values[5] as int
}

pub fn total(values: &[u64; 6]) -> (total: u128)
    ensures total as int == total_view(values@)
{
    values[0] as u128 + values[1] as u128 + values[2] as u128
        + values[3] as u128 + values[4] as u128 + values[5] as u128
}

fn pay_color(required: u64, available: u64, payment: u64) -> (remaining: Option<u64>)
    ensures
        match remaining {
            Some(value) => required <= payment
                && value as int + payment as int == available as int,
            None => required > payment || payment > available,
        }
{
    if required > payment || payment > available {
        None
    } else {
        Some(available - payment)
    }
}

pub fn pay_exact(required: &[u64; 6], available: &[u64; 6], payment: &[u64; 6], generic: u64)
    -> (remaining: Option<[u64; 6]>)
    ensures
        remaining.is_some() <==> (
            total_view(payment@) == total_view(required@) + generic as int
            && forall|i: int| 0 <= i < 6 ==> required@[i] <= (#[trigger] payment@[i]) <= available@[i]),
        match remaining {
            Some(pool) => {
                &&& total_view(payment@) == total_view(required@) + generic as int
                &&& forall|i: int| 0 <= i < 6 ==> (
                    required@[i] <= payment@[i]
                        && (#[trigger] pool@[i]) as int + payment@[i] as int == available@[i] as int)
                &&& total_view(pool@) + total_view(payment@) == total_view(available@)
            },
            None => total_view(payment@) != total_view(required@) + generic as int
                || exists|i: int| 0 <= i < 6 && (required@[i] > (#[trigger] payment@[i]) || payment@[i] > available@[i]),
        }
{
    if total(payment) != total(required) + generic as u128 {
        return None;
    }
    let pool = [
        pay_color(required[0], available[0], payment[0])?,
        pay_color(required[1], available[1], payment[1])?,
        pay_color(required[2], available[2], payment[2])?,
        pay_color(required[3], available[3], payment[3])?,
        pay_color(required[4], available[4], payment[4])?,
        pay_color(required[5], available[5], payment[5])?,
    ];
    assert forall|i: int| 0 <= i < 6 implies (
        required@[i] <= payment@[i]
            && (#[trigger] pool@[i]) as int + payment@[i] as int == available@[i] as int)
    by {
        assert(i == 0 || i == 1 || i == 2 || i == 3 || i == 4 || i == 5);
    };
    Some(pool)
}

pub open spec fn capped(available: nat, demand: nat) -> nat {
    if available < demand { available } else { demand }
}

pub fn cap_mana(available: u64, demand: u64) -> (core: u64)
    ensures core as nat == capped(available as nat, demand as nat),
{
    if available < demand { available } else { demand }
}

pub proof fn affordable_offset_preserves_mana_core(available: nat, demand: nat, offset: nat)
    requires demand <= available,
    ensures
        capped(available + offset, demand) == capped(available, demand),
        available + offset - capped(available + offset, demand)
            == available - capped(available, demand) + offset,
{
}

}
