use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::ByteAngle;
use mcrs_minecraft_protocol_translation_rules::Handled;

use crate::stack;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;

use mcrs_minecraft_protocol_clientbound::packet_ids::v777::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound as source;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_field::entity_data_index::ZOMBIE_FROSTBITE_CONVERSION_777;
use mcrs_minecraft_protocol_translation_core::HolderIds;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, HopContext, LoginParts, Part, Records, SessionState, split_login,
};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, DataEntry, DataPacket, Walks, WindowEnd, add_entity, entity_ref, hidden_window,
    map_entity_data, map_entity_value, map_particle, map_sound,
};

use crate::configuration::HOVERS;
use crate::state::State;

const ZOMBIE_FAMILY: [EntityType; 6] = [
    EntityType::Zombie,
    EntityType::Husk,
    EntityType::Drowned,
    EntityType::ZombifiedPiglin,
    EntityType::ZombieVillager,
    EntityType::Frostbite,
];

const KNOCKBACK_CENTER: [f64; 3] = [0.0, 10_000_000.0, 0.0];
const AIR_STATE: u32 = 0;

pub(crate) fn lossy(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
    rule: fn(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let session = &mut *c.session;
    let mut stacks = Stacks::new(
        &c.hop.down,
        HolderIds::empty(),
        &mut session.counters.degraded,
    );
    c.out
        .edit(target, frame.body, |e| rule(&mut stacks, e))
        .map(|()| Handled::Done)
}

pub(crate) fn respawn(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let seed = session.settings.hashed_seed.unwrap_or(0);
    out.edit(target::RESPAWN, body, |e| spawn_info(seed, e))
        .map(|()| Handled::Done)
}

pub(crate) fn add_entity_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    add_entity(
        &c.hop.down,
        target::ADD_ENTITY,
        |_| None,
        frame.body,
        &mut c.out,
    )?;
    Ok(Handled::Done)
}

pub(crate) fn login(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let seed = session.settings.hashed_seed.unwrap_or(0);
    let LoginParts { head, .. } = split_login(body)?;
    out.edit(target::LOGIN, body, |e| {
        e.bytes(head.len())?;
        spawn_info(seed, e)
    })
    .map(|()| Handled::Done)
}

fn spawn_info(seed: i64, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    let dimension = e.read::<&[u8]>()?;
    e.insert(&dimension, &seed)?;
    let modes = e.bytes(2)?;
    e.insert(&modes, &0u8)
}

pub(crate) fn position_sync(body: &[u8], out: &mut Records<'_>) -> Result<Handled, TranslateError> {
    let mut entity = 0;
    let mut head_yaw = 0.0;
    out.edit(target::ENTITY_POSITION_SYNC, body, |e| {
        entity = e.read::<VarInt>()?.value().0;
        match e.read::<VarInt>()?.value().0 {
            0 => {
                e.bytes(24)?;
            }
            1 => {
                let steps = e.read::<VarInt>()?.value().0;
                for _ in 0..steps {
                    e.bytes(24)?;
                    e.read::<VarInt>()?;
                }
                let on_ground = e.bytes(1)?;
                e.remove(&on_ground)?;
            }
            _ => return Err(MALFORMED),
        }
        e.bytes(8)?;
        let yaw = e.read::<f32>()?;
        head_yaw = *yaw.value();
        e.remove(&yaw)
    })?;
    out.edit(target::ROTATE_HEAD, &[], |e| {
        e.insert(
            &e.here(),
            &(VarInt(entity), ByteAngle::from_degrees(head_yaw).0),
        )
    })?;
    Ok(Handled::Done)
}

pub(crate) fn relative_move(
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = body;
    VarInt::decode(&mut input)?;
    let properties = VarInt::decode(&mut input)?.0;
    if (properties as u32 >> 1) as i32 <= 0 {
        return Ok(Handled::Pass);
    }
    out.edit(id, body, |e| {
        e.read::<VarInt>()?;
        e.read::<VarInt>()?;
        let flags = e.bytes(1)?;
        e.remove(&flags)
    })
    .map(|()| Handled::Done)
}

pub(crate) fn explosion(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    let center = e.bytes(32)?;
    e.insert(&center, &0u8)?;
    let particle_flag = e.read::<u8>()?;
    e.remove(&particle_flag)?;
    if *particle_flag.value() != 0 {
        particle(stacks, e)?;
    } else {
        empty_particle(down, e, &particle_flag)?;
    }
    let sound_flag = e.read::<u8>()?;
    e.remove(&sound_flag)?;
    let sound_present = *sound_flag.value() != 0;
    if sound_present {
        map_sound(stacks, &[], e)?;
    } else {
        e.insert(&sound_flag, &empty_sound_holder(down)?)?;
    }
    let block_particles = *e.length()?.value();
    for _ in 0..block_particles {
        particle(stacks, e)?;
        e.bytes(8)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    e.insert(&e.here(), &u8::from(sound_present))
}

pub(crate) fn knockback(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input)?.0;
    if session.player != Some(entity) {
        session.count_drop();
        return Ok(Handled::Done);
    }
    let knockback = LpVec3::decode(&mut input)
        .map_err(|_| MALFORMED)?
        .0
        .to_array();
    let down = hop.down;
    out.edit(target::EXPLODE, &[], |e| {
        let at = e.here();
        e.insert(&at, &(KNOCKBACK_CENTER, 0.0f32, 0i32, 1u8))?;
        e.insert(&at, &knockback)?;
        empty_particle(&down, e, &at)?;
        e.insert(&at, &(empty_sound_holder(&down)?, VarInt(0), 0u8))
    })?;
    session.count_emulation();
    Ok(Handled::Done)
}

fn empty_sound_holder(down: &Remaps) -> Result<VarInt, TranslateError> {
    let empty = down.item.to().empty_sound();
    let holder = empty
        .and_then(|empty| empty.checked_add(1))
        .and_then(|holder| i32::try_from(holder).ok());
    holder.map(VarInt).ok_or(TranslateError::Internal)
}

fn empty_particle<'a, T>(
    down: &Remaps,
    e: &mut Editor<'a, '_>,
    after: &Part<'a, T>,
) -> Result<(), TranslateError> {
    let particle = VarInt(
        down.particle_type
            .wire(u32::from(ParticleType::Block.id().number()))?,
    );
    let air = VarInt(down.block_state.wire(AIR_STATE)?);
    e.insert(after, &(particle, air))
}

pub(crate) fn particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    map_particle(stacks, e, stack::down)
}

pub(crate) fn open_screen(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    let window = VarInt::decode(&mut input)?.0;
    let menu = u32::try_from(VarInt::decode(&mut input)?.0).map_err(|_| MALFORMED)?;
    if c.hop.down.menu.get(menu).is_none() {
        c.state.jukebox_windows.hide(window);
        c.session.count_drop();
        return Ok(Handled::Done);
    }
    c.state.jukebox_windows.show(window);
    Ok(Handled::Pass)
}

pub(crate) fn container(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let end = if frame.id == source::CONTAINER_CLOSE {
        WindowEnd::Closes
    } else {
        WindowEnd::Stays
    };
    hidden_window(&mut c.state.jukebox_windows, c.session, frame.body, end)
}

pub(crate) fn data_index(kind: EntityType, index: u8) -> Option<u8> {
    if !ZOMBIE_FAMILY.contains(&kind) || index < ZOMBIE_FROSTBITE_CONVERSION_777 {
        return Some(index);
    }
    (index > ZOMBIE_FROSTBITE_CONVERSION_777).then(|| index.saturating_sub(1))
}

pub(crate) fn entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let kind = entity_ref(hop, session, body)?.kind;
    let zombie = kind.is_some_and(|kind| ZOMBIE_FAMILY.contains(&kind));
    let packet = DataPacket {
        target: target::SET_ENTITY_DATA,
        body,
        untyped_from: kind.is_none().then_some(ZOMBIE_FROSTBITE_CONVERSION_777),
    };
    map_entity_data(hop, session, out, packet, |stacks, e, field| {
        let index = *field.value();
        if zombie && index == ZOMBIE_FROSTBITE_CONVERSION_777 {
            let mut probe = e.rest();
            VarInt::decode(&mut probe)?;
            if probe.first().is_some_and(|value| *value != 0) {
                stacks.count(1);
            }
            let mut discarded = 0u64;
            let mut removed = Stacks::new(stacks.remaps(), HolderIds::empty(), &mut discarded);
            data_value(&mut removed, e)?;
            return Ok(DataEntry::Removed);
        }
        if zombie && index > ZOMBIE_FROSTBITE_CONVERSION_777 {
            e.replace(field, &(index - 1))?;
        }
        let lost = data_value(stacks, e)?;
        stacks.count(lost);
        Ok(DataEntry::Kept)
    })?;
    Ok(Handled::Done)
}

fn data_value(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
    let serializer = e.read::<VarInt>()?.value().0;
    map_entity_value(
        stacks,
        e,
        serializer,
        &HOVERS,
        Walks {
            stack: stack::down,
            particle,
        },
    )
}
