use super::*;
use definitions::Definition;

#[derive(Clone, Copy)]
struct Candidate {
    object: usize,
    ability: usize,
}

impl Candidate {
    fn definition<'a>(self, field: &'a Field<'_>) -> &'a Definition {
        &field.objects[self.object].front.definitions[self.ability]
    }

    fn reads_layer(self, field: &Field) -> bool {
        match self.definition(field) {
            Definition::ColorsOf { .. } | Definition::CreatureTypesOf { .. } => true,
            Definition::Stats { power, toughness } => power
                .iter()
                .chain(toughness)
                .any(definitions::Formula::reads_stats),
            _ => false,
        }
    }

    fn result(self, game: &Game, field: &Field) -> Result<Output> {
        let source = &field.objects[self.object];
        let face = &source.front;
        let mut subtypes = Vec::new();
        match self.definition(field) {
            Definition::Stats { power, toughness } => {
                let evaluate =
                    |formula: &definitions::Formula| formula.evaluate(game, source, &field.objects);
                return Ok(Output::Stats(
                    power.as_ref().map(evaluate).transpose()?,
                    toughness.as_ref().map(evaluate).transpose()?,
                ));
            }
            Definition::Colors { colors } => {
                let mut colors = colors.clone();
                colors.sort_unstable();
                colors.dedup();
                return Ok(Output::Colors(colors));
            }
            Definition::Devoid {} => return Ok(Output::Colors(Vec::new())),
            Definition::ColorsOf { permanents } => {
                let mut colors = Vec::new();
                for object in &field.objects {
                    if permanents.matches(game, source, object) {
                        colors.extend_from_slice(&object.front.colors);
                    }
                }
                colors.sort_unstable();
                colors.dedup();
                return Ok(Output::Colors(colors));
            }
            Definition::Changeling {} => {
                if face.types.contains(&Kind::Creature) || face.types.contains(&Kind::Kindred) {
                    subtypes.extend(subtypes::creatures().map(str::to_owned));
                }
            }
            Definition::Subtypes { subtypes: names } => {
                for name in names {
                    if subtypes::can_have(&face.types, name)? {
                        subtypes.push(name.clone());
                    }
                }
            }
            Definition::CreatureTypesOf { permanents } => {
                if face.types.contains(&Kind::Creature) || face.types.contains(&Kind::Kindred) {
                    for object in &field.objects {
                        if permanents.matches(game, source, object) {
                            for name in &object.front.subtypes {
                                if subtypes::category(name)? == Kind::Creature {
                                    subtypes.push(name.clone());
                                }
                            }
                        }
                    }
                }
            }
            Definition::CopyExcept { .. } => {
                return Err(unsupported("707.9d", "unresolvedCopyException"));
            }
        }
        subtypes.sort_unstable();
        subtypes.dedup();
        Ok(Output::Add(subtypes))
    }
}

#[derive(PartialEq, Eq)]
enum Output {
    Add(Vec<String>),
    Colors(Vec<u8>),
    Stats(Option<i64>, Option<i64>),
}

impl Output {
    fn apply(self, face: &mut Face) {
        match self {
            Self::Add(names) => {
                for name in names {
                    insert(&mut face.subtypes, name);
                }
            }
            Self::Colors(colors) => face.colors = colors,
            Self::Stats(power, toughness) => {
                face.power = stat(face.power, power, None);
                face.toughness = stat(face.toughness, toughness, None);
            }
        }
    }
}

impl Field<'_> {
    fn next_definition(
        &self,
        game: &Game,
        pending: &[Candidate],
        budget: &mut usize,
    ) -> Result<usize> {
        let n = pending.len();
        // Numeric formulas may scan cards in zones outside the projected field.
        let objects = if matches!(pending[0].definition(self), Definition::Stats { .. }) {
            game.objects.len()
        } else {
            self.objects.len()
        };
        let cost = n
            .checked_mul(n)
            .and_then(|cost| cost.checked_mul(n.max(objects)))
            .ok_or_else(capacity)?;
        *budget = budget.checked_sub(cost).ok_or_else(capacity)?;
        let before: Vec<_> = pending
            .iter()
            .map(|candidate| candidate.result(game, self))
            .collect::<Result<_>>()?;
        let mut edges = vec![vec![false; n]; n];
        for (a, prerequisite) in pending.iter().enumerate() {
            let mut preview = self.clone();
            prerequisite
                .result(game, self)?
                .apply(&mut preview.objects[prerequisite.object].front);
            for (b, dependent) in pending.iter().enumerate() {
                if a != b && dependent.reads_layer(self) {
                    edges[b][a] = before[b] != dependent.result(game, &preview)?;
                }
            }
        }
        Self::eligible(&edges)
    }

    pub(super) fn define(&mut self, game: &Game, part: Layer, budget: &mut usize) -> Result<()> {
        let mut pending = Vec::new();
        for (object, source) in self.objects.iter().enumerate() {
            for (ability, definition) in source.front.definitions.iter().enumerate() {
                let layer = match definition {
                    Definition::Stats { .. } => Layer::Define,
                    Definition::Colors { .. }
                    | Definition::ColorsOf { .. }
                    | Definition::Devoid {} => Layer::Colors,
                    Definition::Changeling {}
                    | Definition::Subtypes { .. }
                    | Definition::CreatureTypesOf { .. } => Layer::Types,
                    Definition::CopyExcept { .. } => {
                        return Err(unsupported("707.9d", "unresolvedCopyException"));
                    }
                };
                if layer == part {
                    pending.push(Candidate { object, ability });
                }
            }
        }
        // A reader can depend on a later-timestamped definition in this layer.
        pending.sort_by_key(|candidate| self.timestamps[candidate.object]);
        while pending.len() > 1 && pending.iter().any(|c| c.reads_layer(self)) {
            let i = self.next_definition(game, &pending, budget)?;
            let candidate = pending.remove(i);
            candidate
                .result(game, self)?
                .apply(&mut self.objects[candidate.object].front);
        }
        for candidate in pending {
            *budget = budget
                .checked_sub(game.objects.len())
                .ok_or_else(capacity)?;
            candidate
                .result(game, self)?
                .apply(&mut self.objects[candidate.object].front);
        }
        Ok(())
    }
}
