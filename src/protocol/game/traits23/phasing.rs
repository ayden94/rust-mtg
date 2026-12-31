use super::*;

pub(in crate::protocol::game) fn phase(tx: &mut Tx) -> Result<()> {
    let members = tx.game.active_members();
    let field = layers::evaluate(&tx.game)?;
    let mut out: std::collections::BTreeMap<_, _> = field
        .iter()
        .filter(|o| o.front.traits23.as_ref().is_some_and(|p| p.phasing))
        .filter_map(|o| {
            o.controller
                .filter(|s| members.contains(s))
                .map(|s| (o.id, s))
        })
        .collect();
    // An indirectly phased attachment follows its host, even if it also has phasing.
    loop {
        let mut changed = false;
        for o in &field {
            tx.spend()?;
            if let Some(attachments::Host::Object(id)) = o.status.attached_to {
                if let Some(&seat) = out.get(&id) {
                    changed |= out.insert(o.id, seat) != Some(seat);
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut incoming = Vec::new();
    for o in &mut tx.game.objects {
        if o.zone != Zone::Battlefield {
            continue;
        }
        if let Some(&active) = out.get(&o.id) {
            o.status
                .traits23
                .get_or_insert_with(Status::default)
                .phased_under = Some(active);
        } else if let Some(s) = &mut o.status.traits23 {
            if s.phased_under.is_some_and(|p| members.contains(&p)) {
                s.phased_under = None;
                incoming.push(o.id);
            }
        }
    }
    if !out.is_empty() || !incoming.is_empty() {
        attachments::phase_in(tx, &incoming)?;
        let combat = &mut tx.game.combat;
        combat.attacks.retain(|a| !out.contains_key(&a.attacker));
        combat
            .blocks
            .retain(|b| !out.contains_key(&b.blocker) && !out.contains_key(&b.attacker));
        combat.first_strikers.retain(|id| !out.contains_key(id));
        combat.blocked.retain(|id| !out.contains_key(id));
        combat.attacking_nothing.retain(|id| !out.contains_key(id));
        combat.defenders.retain(|id, _| !out.contains_key(id));
        tx.emit(
            &["702.26a", "702.26g"],
            "phased",
            json!({"out":out.keys().collect::<Vec<_>>(),"in":incoming}),
        );
    }
    Ok(())
}
