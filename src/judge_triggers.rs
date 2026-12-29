use vstd::prelude::*;

verus! {

pub struct Decision {
    pub enqueue: bool,
    pub retain: bool,
}

// A failed intervening-if check does not spend a one-shot. Once the
// ability has triggered, its eventual fate on the stack is irrelevant.
pub fn transition(each_this_turn: bool, cleanup: bool, event_matches: bool, condition: bool)
    -> (result: Decision)
    ensures
        result.enqueue <==> !cleanup && event_matches && condition,
        result.retain <==> if each_this_turn { !cleanup } else { !result.enqueue },
        cleanup ==> !result.enqueue && (result.retain == !each_this_turn),
        !cleanup && !result.enqueue ==> result.retain,
        result.enqueue && result.retain ==> each_this_turn,
{
    if cleanup {
        Decision { enqueue: false, retain: !each_this_turn }
    } else if event_matches && condition {
        Decision { enqueue: true, retain: each_this_turn }
    } else {
        Decision { enqueue: false, retain: true }
    }
}

}
