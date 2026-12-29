use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub enum CreatureFate {
    Survives,
    ZeroToughness,
    LethalDamage,
    Deathtouch,
}

pub fn creature_fate(toughness: i64, damage: u64, deathtouch: bool, indestructible: bool)
    -> (fate: CreatureFate)
    ensures
        matches!(fate, CreatureFate::ZeroToughness) <==> toughness <= 0,
        matches!(fate, CreatureFate::LethalDamage) <==>
            toughness > 0 && !indestructible && damage as int >= toughness as int,
        matches!(fate, CreatureFate::Deathtouch) <==>
            toughness > 0 && !indestructible && (damage as int) < toughness as int && deathtouch,
        matches!(fate, CreatureFate::Survives) <==>
            toughness > 0 && (indestructible || ((damage as int) < toughness as int && !deathtouch)),
{
    if toughness <= 0 {
        CreatureFate::ZeroToughness
    } else if indestructible {
        CreatureFate::Survives
    } else if damage >= toughness as u64 {
        CreatureFate::LethalDamage
    } else if deathtouch {
        CreatureFate::Deathtouch
    } else {
        CreatureFate::Survives
    }
}

pub fn cancel_pairs(plus: u64, minus: u64) -> (remaining: (u64, u64))
    ensures
        remaining.0 == 0 || remaining.1 == 0,
        remaining.0 <= plus && remaining.1 <= minus,
        plus as int - remaining.0 as int == minus as int - remaining.1 as int,
        remaining.0 as int - remaining.1 as int == plus as int - minus as int,
{
    if plus >= minus { (plus - minus, 0) } else { (0, minus - plus) }
}

}
