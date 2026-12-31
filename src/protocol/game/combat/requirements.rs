use super::*;

fn pair_score(game: &Game, blocker: Id, attacker: Id) -> usize {
    let specific = game.combat_rules.iter().filter(|rule| {
        matches!(rule, Restriction::MustBlockAttacker { blocker: b, attacker: a }
            if *b == blocker && *a == attacker)
    });
    let provoked = game
        .combat
        .battle23
        .iter()
        .filter(|pair| pair.blocker == blocker && pair.attacker == attacker);
    specific.count() + provoked.count()
}

pub(super) fn multiple(
    tx: &mut Tx,
    attackers: &BTreeMap<Id, &Object>,
    blockers: &BTreeMap<Id, &Object>,
    declared: &BTreeSet<(Id, Id)>,
) -> Result<()> {
    let mut pairs = Vec::new();
    let mut upper = 0usize;
    let mut proposed = 0usize;
    for (i, b) in blockers.values().enumerate() {
        let mut eligible = false;
        let mut used = false;
        for (j, a) in attackers.values().enumerate() {
            tx.spend()?;
            if !can_intercept(b, a) || !allowed_pair(b, a, &tx.game) {
                continue;
            }
            eligible = true;
            let score = pair_score(&tx.game, b.id, a.id);
            upper += score;
            if declared.contains(&(b.id, a.id)) {
                used = true;
                proposed += score;
            }
            // A voluntary edge only improves a declaration as a menace companion.
            if score != 0 || has(b, Keyword::MustBlock) || has(a, Keyword::Menace) {
                pairs.push((i, j, score));
            }
        }
        if has(b, Keyword::MustBlock) {
            upper += usize::from(eligible);
            proposed += usize::from(used);
        }
    }
    if proposed == upper {
        return Ok(());
    }
    let mut active = vec![false; pairs.len()];
    let mut outgoing = vec![0usize; blockers.len()];
    let mut incoming = vec![0usize; attackers.len()];
    loop {
        let next = crate::judge_combat24::next_edge(&active);
        if next == active.len() {
            return Ok(());
        }
        active[..next].fill(false);
        active[next] = true;
        outgoing.fill(0);
        incoming.fill(0);
        let mut score = 0;
        for (&on, &(i, j, points)) in active.iter().zip(&pairs) {
            tx.spend()?;
            if on {
                outgoing[i] += 1;
                incoming[j] += 1;
                score += points;
            }
        }
        if !outgoing.iter().zip(blockers.values()).all(|(&n, b)| {
            score += usize::from(n > 0 && has(b, Keyword::MustBlock));
            crate::judge_combat24::within_capacity(n, combat24::conditions(b).additional_blocks)
        }) {
            continue;
        }
        if score > proposed
            && incoming.iter().zip(attackers.values()).all(|(&n, a)| {
                let limit = combat24::conditions(a)
                    .maximum_blockers
                    .map_or(usize::MAX, usize::from);
                legal_group(n, limit, has(a, Keyword::Menace))
            })
        {
            return Err(illegal("509.1c", "blockRequirement"));
        }
    }
}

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
            let score = usize::from(has(b, Keyword::MustBlock)) + pair_score(&tx.game, b.id, a.id);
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
