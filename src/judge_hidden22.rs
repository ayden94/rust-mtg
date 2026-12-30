use vstd::prelude::*;

verus! {

pub fn discover_hit(land: bool, mana_value: u64, limit: u64) -> (hit: bool)
    ensures hit <==> !land && mana_value <= limit,
{
    !land && mana_value <= limit
}

pub fn printed_route(concealed_origin: bool, creature_card: bool, mana_cost: bool) -> (ok: bool)
    ensures ok <==> concealed_origin && creature_card && mana_cost,
{
    concealed_origin && creature_card && mana_cost
}

}
