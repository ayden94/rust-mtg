use super::*;

pub(in crate::protocol::game) fn phase(tx: &mut Tx) -> Result<()> {
    let active = tx.game.active;
    let field = layers::evaluate(&tx.game)?;
    let mut out: BTreeSet<_> = field
        .iter()
        .filter(|o| {
            o.controller == Some(active) && o.front.traits23.as_ref().is_some_and(|p| p.phasing)
        })
        .map(|o| o.id)
        .collect();
    loop {
        let len = out.len();
        for o in &field {
            tx.spend()?;
            if matches!(o.status.attached_to, Some(attachments::Host::Object(id)) if out.contains(&id))
            {
                out.insert(o.id);
            }
        }
        if out.len() == len {
            break;
        }
    }
    let mut incoming = Vec::new();
    for o in &mut tx.game.objects {
        if o.zone != Zone::Battlefield {
            continue;
        }
        if out.contains(&o.id) {
            o.status
                .traits23
                .get_or_insert_with(Status::default)
                .phased_under = Some(active);
        } else if let Some(s) = &mut o.status.traits23 {
            if s.phased_under == Some(active) {
                s.phased_under = None;
                incoming.push(o.id);
            }
        }
    }
    if !out.is_empty() || !incoming.is_empty() {
        attachments::phase_in(tx, &incoming)?;
        let combat = &mut tx.game.combat;
        combat.attacks.retain(|a| !out.contains(&a.attacker));
        combat
            .blocks
            .retain(|b| !out.contains(&b.blocker) && !out.contains(&b.attacker));
        combat.first_strikers.retain(|id| !out.contains(id));
        combat.blocked.retain(|id| !out.contains(id));
        combat.attacking_nothing.retain(|id| !out.contains(id));
        combat.defenders.retain(|id, _| !out.contains(id));
        tx.emit(
            &["702.26a", "702.26g"],
            "phased",
            json!({"out":out,"in":incoming}),
        );
    }
    Ok(())
}
