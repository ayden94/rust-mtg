use super::*;

#[derive(Clone, Copy)]
struct OptionScore {
    attacker: Option<usize>,
    score: usize,
}

pub(super) fn check(
    tx: &mut Tx,
    attackers: &BTreeMap<Id, &Object>,
    blockers: &BTreeMap<Id, &Object>,
    blocks: &[Block],
) -> Result<()> {
    let declared: BTreeMap<_, _> = blocks.iter().map(|b| (b.blocker, b.attacker)).collect();
    let mut rows = Vec::new();
    let mut proposed = 0;
    let mut upper = 0;
    let menace: Vec<_> = attackers
        .values()
        .map(|a| has(a, Keyword::Menace))
        .collect();
    for b in blockers.values() {
        tx.spend()?;
        let mut options = vec![OptionScore {
            attacker: None,
            score: 0,
        }];
        let mut best = 0;
        for (index, a) in attackers.values().enumerate() {
            tx.spend()?;
            if !can_intercept(b, a) || !allowed_pair(b, a, &tx.game) {
                continue;
            }
            let specific = tx
                .game
                .combat_rules
                .iter()
                .filter(|r| {
                    matches!(r, Restriction::MustBlockAttacker { blocker, attacker }
                    if *blocker == b.id && *attacker == a.id)
                })
                .count();
            let provoked = tx
                .game
                .combat
                .battle23
                .iter()
                .filter(|r| r.blocker == b.id && r.attacker == a.id)
                .count();
            let score = usize::from(has(b, Keyword::MustBlock)) + specific + provoked;
            if declared.get(&b.id) == Some(&a.id) {
                proposed += score;
            }
            best = best.max(score);
            // A zero-score assignment only helps by accompanying a menace block.
            if score != 0 || menace[index] {
                options.push(OptionScore {
                    attacker: Some(index),
                    score,
                });
            }
        }
        upper += best;
        if options.len() > 1 {
            options.sort_by_key(|option| std::cmp::Reverse(option.score));
            rows.push(options);
        }
    }
    if upper == proposed {
        return Ok(());
    }
    if !menace.contains(&true) {
        return Err(illegal("509.1c", "blockRequirement"));
    }
    // A specific blocker requirement or protection can make the eligible
    // sets non-nested. Compare complete assignments, not independent maxima.
    let mut digits = vec![0; rows.len()];
    let mut counts = vec![0; attackers.len()];
    loop {
        counts.fill(0);
        let mut total = 0;
        for (row, &digit) in rows.iter().zip(&digits) {
            tx.spend()?;
            let item: OptionScore = row[digit];
            if let Some(index) = item.attacker {
                counts[index] += 1;
            }
            total += item.score;
        }
        if total > proposed
            && counts
                .iter()
                .zip(&menace)
                .all(|(&n, &m)| legal_group(n, usize::MAX, m))
        {
            return Err(illegal("509.1c", "blockRequirement"));
        }
        let mut advanced = false;
        for (digit, row) in digits.iter_mut().zip(&rows) {
            *digit += 1;
            if *digit < row.len() {
                advanced = true;
                break;
            }
            *digit = 0;
        }
        if !advanced {
            return Ok(());
        }
    }
}
