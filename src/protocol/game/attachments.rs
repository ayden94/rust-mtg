use super::*;
use crate::judge_attachments::{allowed, reattach, Attachment, Link};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(untagged, deny_unknown_fields)]
pub enum Host {
    Object(Id),
    Player { player: Seat },
}

impl From<&Target> for Host {
    fn from(target: &Target) -> Self {
        match *target {
            Target::Object(id) => Self::Object(id),
            Target::Player(player) => Self::Player { player },
        }
    }
}

impl Host {
    fn key(self) -> u128 {
        match self {
            Self::Object(id) => crate::judge_modes::target_key(false, id),
            Self::Player { player } => crate::judge_modes::target_key(true, u64::from(player)),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Quality {
    Color(u8),
    Type(Kind),
    Subtype(String),
    Colorless,
    Everything,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Exception {
    ThisAura,
    AllAuras,
    AlreadyAttached,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Grant {
    quality: Quality,
    except: Option<Exception>,
}

#[derive(Clone, Debug)]
pub struct ActiveGrant {
    source: Id,
    grant: Grant,
    snapshot: Vec<Id>,
}

fn snapshot(item: &Object, host: Host, field: &[Object]) -> Option<Vec<Id>> {
    let grant = item.front.grants_protection.as_ref()?;
    if grant.except != Some(Exception::AlreadyAttached) {
        return None;
    }
    Some(
        field
            .iter()
            .filter(|o| {
                (o.id == item.id || o.status.attached_to == Some(host))
                    && matches_quality(&o.front, &grant.quality)
            })
            .map(|o| o.id)
            .collect(),
    )
}

fn forget(game: &mut Game, id: Id) {
    for o in &mut game.objects {
        if let Some(ids) = &mut o.status.exempt_attachments {
            ids.retain(|&i| i != id);
        }
    }
}

// Project grants after ability removal, never into copiable values. An imported
// already-attached exception needs its actual historical set, not today's links.
pub fn project(field: &mut [Object]) -> Result<()> {
    for i in 0..field.len() {
        let aura = &field[i];
        let Some(grant) = &aura.front.grants_protection else {
            if aura.status.exempt_attachments.is_some() {
                return Err(unsupported("702.16p", "changedProtectionGrant"));
            }
            continue;
        };
        let Some(host) = aura.status.attached_to else {
            continue;
        };
        if !matches!(kind(&aura.front), Attachment::Aura) {
            return Err(unsupported("702.16n", "nonAuraGrant"));
        }
        let Host::Object(id) = host else {
            return Err(unsupported("702.16n", "nonCreatureGrant"));
        };
        let Some(recipient) = field.iter().position(|o| o.id == id) else {
            if matches!(
                aura.front.enchant,
                Some(Enchant::GraveyardCard | Enchant::GraveyardCreature | Enchant::Spell)
            ) {
                return Err(unsupported("702.16n", "nonCreatureGrant"));
            }
            continue;
        };
        if !field[recipient].front.types.contains(&Kind::Creature) {
            continue;
        }
        let snapshot = match (&aura.status.exempt_attachments, grant.except) {
            (Some(ids), Some(Exception::AlreadyAttached)) => ids.clone(),
            (None, Some(Exception::AlreadyAttached)) | (Some(_), _) => {
                return Err(unsupported("702.16p", "protectionHistory"))
            }
            _ => Vec::new(),
        };
        let active = ActiveGrant {
            source: aura.id,
            grant: grant.clone(),
            snapshot,
        };
        field[recipient].front.aura_grants.push(active);
    }
    Ok(())
}

fn attachment_blocked(host: &Object, item: &Object) -> bool {
    host.front
        .protection
        .iter()
        .any(|q| matches_quality(&item.front, q))
        || host.front.aura_grants.iter().any(|active| {
            let exception = active.grant.except;
            crate::judge_link21::bars_attachment(
                matches_quality(&item.front, &active.grant.quality),
                item.status.attached_to == Some(Host::Object(host.id)),
                exception == Some(Exception::ThisAura) && active.source == item.id,
                exception == Some(Exception::AllAuras)
                    && matches!(kind(&item.front), Attachment::Aura),
                exception == Some(Exception::AlreadyAttached) && active.snapshot.contains(&item.id),
            )
        })
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Enchant {
    Player,
    Opponent,
    GraveyardCard,
    GraveyardCreature,
    Spell,
    Permanent,
    Creature,
    Land,
    Artifact,
    OwnCreature,
    OpposingCreature,
}

pub fn zero(n: &u64) -> bool {
    *n == 0
}

fn kind(face: &Face) -> Attachment {
    let has = |name: &str| face.subtypes.iter().any(|s| s.eq_ignore_ascii_case(name));
    if has("Aura") && face.types.contains(&Kind::Enchantment) {
        Attachment::Aura
    } else if has("Equipment") && face.types.contains(&Kind::Artifact) {
        Attachment::Equipment
    } else if has("Fortification") && face.types.contains(&Kind::Artifact) {
        Attachment::Fortification
    } else {
        Attachment::Other
    }
}

pub(super) fn matches_quality(source: &Face, q: &Quality) -> bool {
    match q {
        Quality::Color(c) => source.colors.contains(c),
        Quality::Type(t) => source.types.contains(t),
        Quality::Subtype(s) => source.subtypes.iter().any(|x| x.eq_ignore_ascii_case(s)),
        Quality::Colorless => source.colors.is_empty(),
        Quality::Everything => true,
    }
}

fn protected(host: &Face, source: &Face) -> bool {
    host.protection.iter().any(|q| matches_quality(source, q))
        || host
            .aura_grants
            .iter()
            .any(|g| matches_quality(source, &g.grant.quality))
}

pub fn equipment(face: &Face) -> bool {
    matches!(kind(face), Attachment::Equipment)
}

pub fn can_block(attacker: &Face, blocker: &Face) -> bool {
    !protected(attacker, blocker)
}

pub fn prevents(game: &Game, field: &[Object], adjustment: &Adjustment) -> Result<bool> {
    if adjustment.kind != Change::Damage {
        return Ok(false);
    }
    let (qualities, grants) = match adjustment.target {
        Target::Player(seat) => (&game.player(seat)?.protection, &[][..]),
        Target::Object(id) => {
            let Some(host) = field.iter().find(|o| o.id == id) else {
                return Ok(false);
            };
            (&host.front.protection, host.front.aura_grants.as_slice())
        }
    };
    if qualities.is_empty() && grants.is_empty() {
        return Ok(false);
    }
    let source = field
        .iter()
        .find(|o| Some(o.id) == adjustment.source)
        .map(|o| &o.front)
        .or(adjustment.face.as_ref())
        .ok_or_else(|| unsupported("702.16e", "missingSourceQuality"))?;
    Ok(qualities.iter().any(|q| matches_quality(source, q))
        || grants
            .iter()
            .any(|g| matches_quality(source, &g.grant.quality)))
}

fn targeting_source(game: &Game, frame: &Frame, rule: &'static str) -> Result<Face> {
    // An activated ability can have a live source outside the battlefield.
    // Its defining abilities still apply until that incarnation leaves.
    if game.objects.iter().any(|o| o.id == frame.source) {
        return definitions::inspect(game, frame.source);
    }
    frame
        .last_known
        .as_deref()
        .cloned()
        .ok_or_else(|| unsupported(rule, "missingSourceQuality"))
}

pub fn targetable(game: &Game, frame: &Frame, object: &Object) -> Result<bool> {
    if let [Effect::Equip { quality }] = frame.effects.as_slice() {
        if frame.spell
            || object.controller != Some(frame.controller)
            || !object.front.types.contains(&Kind::Creature)
            || quality
                .as_ref()
                .is_some_and(|q| !matches_quality(&object.front, q))
        {
            return Ok(false);
        }
    }
    if frame.spell {
        let source = game.object(frame.source)?;
        if matches!(kind(&source.front), Attachment::Aura)
            && !restriction(&source.front, frame.controller, object)?
        {
            return Ok(false);
        }
    }
    let qualified = !object.front.hexproof_from.is_empty()
        && game.opponents(frame.controller, object.controller.unwrap_or(object.owner));
    if !qualified && object.front.protection.is_empty() && object.front.aura_grants.is_empty() {
        return Ok(true);
    }
    let source = targeting_source(game, frame, if qualified { "702.11d" } else { "702.16b" })?;
    if qualified
        && object
            .front
            .hexproof_from
            .iter()
            .any(|q| matches_quality(&source, q))
    {
        return Ok(false);
    }
    Ok(!protected(&object.front, &source))
}

fn restriction(face: &Face, owner: Seat, host: &Object) -> Result<bool> {
    let creature = host.front.types.contains(&Kind::Creature);
    Ok(match face.enchant {
        Some(Enchant::Permanent) => true,
        Some(Enchant::Creature) => creature,
        Some(Enchant::Land) => host.front.types.contains(&Kind::Land),
        Some(Enchant::Artifact) => host.front.types.contains(&Kind::Artifact),
        Some(Enchant::OwnCreature) => creature && host.controller == Some(owner),
        Some(Enchant::OpposingCreature) => creature && host.controller != Some(owner),
        Some(_) => false,
        None => return Err(unsupported("303.4", "missingEnchantRestriction")),
    })
}

fn permanent_link(item: &Object, host: &Object) -> Result<bool> {
    let attachment = kind(&item.front);
    let enchanted = matches!(attachment, Attachment::Aura)
        && restriction(&item.front, item.controller.unwrap_or(item.owner), host)?;
    Ok(allowed(Link {
        attachment,
        self_link: item.id == host.id,
        item_creature: item.front.types.contains(&Kind::Creature)
            && !active23::reconfigures(&item.front),
        host_creature: host.front.types.contains(&Kind::Creature),
        host_land: host.front.types.contains(&Kind::Land),
        enchanted,
        protected: attachment_blocked(host, item),
    }))
}

fn other_host(game: &Game, face: &Face, actor: Seat, host: Host) -> Result<bool> {
    let enchant = face
        .enchant
        .ok_or_else(|| unsupported("303.4", "missingEnchantRestriction"))?;
    match host {
        Host::Player { player } => {
            let legal = match enchant {
                Enchant::Player => game.live(player),
                Enchant::Opponent => game.opponents(actor, player),
                _ => false,
            };
            Ok(legal)
        }
        Host::Object(id) => {
            let Some(o) = game.objects.iter().find(|o| o.id == id) else {
                return Ok(false);
            };
            Ok(match enchant {
                Enchant::Spell => o.zone == Zone::Stack,
                Enchant::GraveyardCard => o.zone == Zone::Graveyard && !o.token,
                Enchant::GraveyardCreature => {
                    o.zone == Zone::Graveyard
                        && !o.token
                        && definitions::inspect(game, id)?
                            .types
                            .contains(&Kind::Creature)
                }
                _ => false,
            })
        }
    }
}

pub fn nonpermanent_target(game: &Game, frame: &Frame, target: &Target) -> Result<bool> {
    if let Target::Player(seat) = *target {
        let qualities = &game.player(seat)?.protection;
        if !qualities.is_empty() {
            let source = targeting_source(game, frame, "702.16b")?;
            if qualities.iter().any(|q| matches_quality(&source, q)) {
                return Ok(false);
            }
        }
    }
    if frame.spell {
        let source = &game.object(frame.source)?.front;
        if matches!(kind(source), Attachment::Aura) {
            return other_host(game, source, frame.controller, target.into());
        }
    }
    Ok(true)
}

fn legal(game: &Game, field: &[Object], item: &Object, host: Host) -> Result<bool> {
    if game.seats26.is_some() {
        let actor = item.controller.unwrap_or(item.owner);
        let local = match host {
            Host::Player { player } => range::in_range(game, actor, player),
            Host::Object(id) => field
                .iter()
                .chain(&game.objects)
                .find(|o| o.id == id)
                .is_some_and(|o| range::reaches_object(game, actor, o)),
        };
        if !local {
            return Ok(false);
        }
    }
    if host == Host::Object(item.id) {
        return Ok(false);
    }
    if let Host::Object(id) = host {
        if let Some(o) = field.iter().find(|o| o.id == id) {
            return Ok(!item.front.types.contains(&Kind::Battle) && permanent_link(item, o)?);
        }
    }
    let aura = matches!(kind(&item.front), Attachment::Aura);
    let protected = match host {
        Host::Player { player } => game
            .player(player)?
            .protection
            .iter()
            .any(|q| matches_quality(&item.front, q)),
        Host::Object(_) => false,
    };
    Ok(crate::judge_link21::nonpermanent_link(
        aura,
        item.front.types.contains(&Kind::Creature),
        item.front.types.contains(&Kind::Battle),
        aura && other_host(
            game,
            &item.front,
            item.controller.unwrap_or(item.owner),
            host,
        )?,
        protected,
    ))
}

pub fn aura_cast(game: &Game, face: &Face, frame: &Frame) -> Result<()> {
    if !matches!(kind(face), Attachment::Aura) {
        return Ok(());
    }
    let [target] = frame.targets.as_slice() else {
        return Err(illegal("303.4a", "auraTarget"));
    };
    let field = layers::evaluate(game)?;
    let host = Host::from(target);
    let valid = match field.iter().find(|o| host == Host::Object(o.id)) {
        Some(o) => restriction(face, frame.controller, o)?,
        None => other_host(game, face, frame.controller, host)?,
    };
    if !valid {
        return Err(illegal("303.4a", "enchantRestriction"));
    }
    Ok(())
}

pub fn attach(tx: &mut Tx, id: Id, host: Host) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let Some(item) = field.iter().find(|o| o.id == id) else {
        return Ok(());
    };
    if item.status.attached_to == Some(host) || !legal(&tx.game, &field, item, host)? {
        return Ok(());
    }
    let latest = field
        .iter()
        .map(|o| o.status.timestamp)
        .chain(tx.game.layers.iter().map(|e| e.timestamp))
        .chain(formats26::latest(&tx.game))
        .max()
        .unwrap_or(0);
    forget(&mut tx.game, id);
    let status = &mut tx.game.object_mut(id)?.status;
    let old = status.attached_to;
    if !reattach(
        &mut old.map(Host::key),
        host.key(),
        &mut status.timestamp,
        latest,
    ) {
        return Err(capacity());
    }
    status.attached_to = Some(host);
    status.active23.reconfigured = active23::reconfigures(&item.front);
    if status.active23.reconfigured {
        effects::permanents::update_combat(tx, item)?;
    }
    tx.game.object_mut(id)?.status.exempt_attachments = snapshot(item, host, &field);
    if let Some(previous) = old {
        unattached(tx, &field, item, previous, "701.3d")?;
    }
    tx.emit(
        &["701.3a", "701.3b", "701.3c"],
        "attached",
        json!({"object":id,"previous":old,"host":host}),
    );
    Ok(())
}

pub(super) fn unattached(
    tx: &mut Tx,
    before: &[Object],
    item: &Object,
    host: Host,
    rule: &'static str,
) -> Result<()> {
    let id = item.id;
    tx.emit(
        &[rule, "603.10c"],
        "detached",
        json!({"object":id,"host":host}),
    );
    let event = Occurrence {
        event: Signal::BecomesUnattached,
        object: Some(id),
        actor: item.controller.unwrap_or(item.owner),
        related: match host {
            Host::Object(old) => Some(old),
            Host::Player { .. } => None,
        },
    };
    if tx.deferred_departure.is_some() {
        tx.deferred_detach.push(event);
        return Ok(());
    }
    settle::observe(tx, before, event)
}

fn clear_link(game: &mut Game, id: Id) -> Result<Option<Host>> {
    let status = &mut game.object_mut(id)?.status;
    let host = status.attached_to.take();
    if host.is_some() {
        status.bestowed = false;
        status.active23.reconfigured = false;
        status.exempt_attachments = None;
        forget(game, id);
    }
    Ok(host)
}

// 702.26i–j: reappearing without the original host isn't a detachment
// event. In particular, bestow ends before projecting the returning face.
pub(super) fn phase_in(tx: &mut Tx, incoming: &[Id]) -> Result<()> {
    for &id in incoming {
        tx.spend()?;
        let present = match tx.game.object(id)?.status.attached_to {
            Some(Host::Player { player }) => tx.game.live(player),
            Some(Host::Object(host)) => tx.game.objects.iter().any(|o| o.id == host),
            None => continue,
        };
        if !present {
            clear_link(&mut tx.game, id)?;
        }
    }
    Ok(())
}

pub fn detach(tx: &mut Tx, before: &[Object], id: Id, rule: &'static str) -> Result<()> {
    if let Some(item) = before.iter().find(|o| o.id == id) {
        if let Some(host) = clear_link(&mut tx.game, id)? {
            unattached(tx, before, item, host, rule)?;
        }
    }
    Ok(())
}

pub(super) fn retire_hosts(
    tx: &mut Tx,
    before: &[Object],
    battlefield_exit: bool,
    removed: impl Fn(Host) -> bool,
) -> Result<()> {
    let mut detached = Vec::new();
    for index in 0..tx.game.objects.len() {
        if battlefield_exit {
            tx.spend()?;
        }
        let o = &mut tx.game.objects[index];
        if o.status.attached_to.is_some_and(&removed) {
            detached.push(o.id);
        }
        if let Some(ids) = &mut o.status.exempt_attachments {
            ids.retain(|&id| !removed(Host::Object(id)));
        }
    }
    for id in detached {
        detach(tx, before, id, "701.3d")?;
    }
    Ok(())
}

pub fn on_entry(tx: &mut Tx, id: Id) -> Result<()> {
    let requested = tx.aura_target.take();
    let field = layers::evaluate(&tx.game)?;
    let item = field
        .iter()
        .find(|o| o.id == id)
        .ok_or(Stop::InvalidState { reason: "entrant" })?;
    if !matches!(kind(&item.front), Attachment::Aura) {
        return Ok(());
    }
    if let Some(h) = requested {
        if !legal(&tx.game, &field, item, h)? {
            return Err(unsupported("303.4i", "auraEntryChanged"));
        }
        return attach(tx, id, h);
    }
    let seat = item.controller.unwrap_or(item.owner);
    let options: Vec<_> = match item.front.enchant {
        Some(Enchant::Player | Enchant::Opponent) => tx
            .game
            .apnap()
            .into_iter()
            .filter(|&s| range::in_range(&tx.game, seat, s))
            .map(|player| Host::Player { player })
            .collect(),
        Some(Enchant::GraveyardCard | Enchant::GraveyardCreature | Enchant::Spell) => tx
            .game
            .objects
            .iter()
            .filter(|o| {
                matches!(o.zone, Zone::Graveyard | Zone::Stack)
                    && range::reaches_object(&tx.game, seat, o)
            })
            .map(|o| Host::Object(o.id))
            .collect(),
        _ => field
            .iter()
            .filter(|o| range::reaches_object(&tx.game, seat, o))
            .map(|o| Host::Object(o.id))
            .collect(),
    };
    let mut candidates = Vec::new();
    for host in options {
        tx.spend()?;
        if legal(&tx.game, &field, item, host)? {
            candidates.push(host);
        }
    }
    if candidates.is_empty() {
        return Err(unsupported("303.4g", "noEnchantableObject"));
    }
    let i = tx.choose(
        seat,
        "303.4f",
        candidates.iter().map(|x| json!(x)).collect(),
    )?;
    attach(tx, id, candidates[i])
}

pub enum Check {
    Keep,
    Detach(&'static str),
    Bury,
}

pub fn check(game: &Game, item: &Object, field: &[Object]) -> Result<Check> {
    let aura = matches!(kind(&item.front), Attachment::Aura);
    if let Some(host) = item.status.attached_to {
        if item.front.types.contains(&Kind::Battle) || item.front.types.contains(&Kind::Creature) {
            return Ok(Check::Detach("704.5p"));
        }
        if legal(game, field, item, host)? {
            return Ok(Check::Keep);
        }
        if item.status.bestowed {
            return Ok(Check::Detach("702.103f"));
        }
        if !aura {
            return Ok(Check::Detach(match kind(&item.front) {
                Attachment::Equipment | Attachment::Fortification => "704.5n",
                _ => "704.5p",
            }));
        }
    }
    Ok(if aura { Check::Bury } else { Check::Keep })
}
