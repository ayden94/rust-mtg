use vstd::prelude::*;

verus! {

pub fn transformed(field: bool, double: bool, back: bool, down: bool, composite: bool) -> (yes: bool)
    ensures yes <==> field && double && back && !down && !composite,
{
    field && double && back && !down && !composite
}

// A command-zone replacement belongs to the physical commander only.
pub fn redirect(primary: bool, mate: bool, chosen: bool) -> (routes: (bool, bool))
    ensures
        routes.0 == (chosen && primary),
        routes.1 == (chosen && mate),
        primary != mate && chosen ==> routes.0 != routes.1,
        !chosen ==> !routes.0 && !routes.1,
{
    (chosen && primary, chosen && mate)
}

}
