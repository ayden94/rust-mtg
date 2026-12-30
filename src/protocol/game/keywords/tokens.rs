use super::*;

fn ability(tap: bool, effects: Vec<Effect>) -> Ability {
    Ability {
        cost: Some(Cost {
            generic: 2,
            tap,
            sacrifice: true,
            ..Cost::default()
        }),
        effects,
        ..Ability::default()
    }
}

fn permanent(subtype: &str, kind: Kind, ability: Ability) -> Face {
    Face {
        name: format!("{subtype} Token"),
        types: vec![kind],
        subtypes: vec![subtype.to_owned()],
        abilities: vec![ability],
        ..Face::default()
    }
}

pub(super) fn create(tx: &mut Tx, player: Seat, token: Predefined) -> Result<Id> {
    use Predefined::*;
    let draw = Effect::Change {
        subject: Subject::Controller,
        kind: Change::Draw,
        amount: 1,
    };
    let (rule, face) = match token {
        Treasure => (
            "111.10a",
            Face {
                name: "Treasure Token".to_owned(),
                types: vec![Kind::Artifact],
                subtypes: vec!["Treasure".to_owned()],
                keywords: vec![Keyword::SacrificeForColor],
                ..Face::default()
            },
        ),
        Clue => (
            "111.10f",
            permanent("Clue", Kind::Artifact, ability(false, vec![draw])),
        ),
        Food => {
            let gain = Effect::Change {
                subject: Subject::Controller,
                kind: Change::GainLife,
                amount: 3,
            };
            (
                "111.10b",
                permanent("Food", Kind::Artifact, ability(true, vec![gain])),
            )
        }
        Walker => (
            "111.10d",
            Face {
                name: "Walker".to_owned(),
                types: vec![Kind::Creature],
                subtypes: vec!["Zombie".to_owned()],
                colors: vec![2],
                power: 2,
                toughness: 2,
                ..Face::default()
            },
        ),
        Shard => {
            let scry = Effect::Scry {
                subject: Subject::Controller,
                count: 1,
            };
            (
                "111.10e",
                permanent("Shard", Kind::Enchantment, ability(false, vec![scry, draw])),
            )
        }
        Mutagen => {
            let counter = Ability {
                cost: Some(Cost {
                    generic: 1,
                    tap: true,
                    sacrifice: true,
                    ..Cost::default()
                }),
                target_kind: TargetKind::Creature,
                min_targets: 1,
                max_targets: 1,
                sorcery_only: true,
                effects: vec![Effect::Change {
                    subject: Subject::Target(0),
                    kind: Change::Plus,
                    amount: 1,
                }],
                ..Ability::default()
            };
            ("111.10v", permanent("Mutagen", Kind::Artifact, counter))
        }
    };
    if tx.game.objects.len() >= 4096 {
        return Err(capacity());
    }
    let id = zones::create(tx, player, face)?;
    tx.emit(
        &["111.10", rule],
        "predefinedToken",
        json!({"player":player,"object":id,"token":token}),
    );
    Ok(id)
}
