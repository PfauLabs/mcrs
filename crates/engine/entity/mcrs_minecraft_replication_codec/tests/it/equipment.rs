use bytes::Bytes;
use mcrs_engine_tile_delta::{
    EntityEvent, Hold, ReplicationCodec, SubjectEvent, Tier, TileDelta, ViewerBytes, ViewerId,
};
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_entity_kind::{
    ClientMotion, LivingKind, TrackingRange, TracksVelocity, UpdateInterval,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_protocol::{Packet, Result, VarInt, record_packets};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEquipment;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_replication::{
    MobReport, MobSpawn, MobState, ReplicationData, SeenStacks, SpawnLook,
};
use mcrs_minecraft_replication_codec::EntityCodec;
use mcrs_minecraft_wire::Decode;
use uuid::Uuid;

use crate::unlisted::spawn;

const SUBJECT: u64 = 3;
const FIRST: ViewerId = ViewerId(8);
const LATE: ViewerId = ViewerId(9);

type Slots = Vec<(EquipmentSlot, WireStack)>;

fn stack(item: u8) -> Result<WireStack> {
    WireStack::decode(&mut &[1, item, 0, 0][..])
}

fn mob() -> SubjectEvent<ReplicationData> {
    let entity_type = EntityType::Zombie;
    SubjectEvent {
        subject: EntityId(SUBJECT),
        event: EntityEvent::Spawn(
            MobReport::Spawn(MobSpawn {
                entity_type,
                tracking_range: TrackingRange::of(entity_type),
                update_interval: UpdateInterval::of(entity_type),
                tracks_velocity: TracksVelocity::of(entity_type),
                client_motion: ClientMotion::of(entity_type),
                living: LivingKind::of(entity_type).is_some(),
                uuid: Uuid::nil(),
                state: MobState::default(),
                look: SpawnLook::Mob(MobLooks::default()),
                entries: Vec::new(),
            })
            .into(),
        ),
    }
}

fn worn(slots: Slots) -> SubjectEvent<ReplicationData> {
    SubjectEvent {
        subject: EntityId(SUBJECT),
        event: EntityEvent::Data(SeenStacks::from_iter(slots).into()),
    }
}

fn apply_events(codec: &mut EntityCodec, tick: u64, events: Vec<SubjectEvent<ReplicationData>>) {
    let tile = TileKey::new(0, 0, 0);
    codec.apply(tick, &TileDelta { tile, events });
}

fn packets(chunks: &[Bytes]) -> Vec<&[u8]> {
    chunks
        .iter()
        .flat_map(|chunk| record_packets(chunk))
        .map(|packet| packet.unwrap())
        .collect()
}

fn equipment(chunks: &[Bytes]) -> Result<Vec<Slots>> {
    let mut sent = Vec::new();
    for mut packet in packets(chunks) {
        if VarInt::decode(&mut packet)?.0 == ClientboundSetEquipment::ID {
            sent.push(ClientboundSetEquipment::decode(&mut packet)?.slots);
        }
    }
    Ok(sent)
}

fn gain(codec: &mut EntityCodec, viewer: ViewerId) -> Vec<Bytes> {
    let mut chunks = Vec::new();
    let gained = Hold::Gain {
        subject: EntityId(SUBJECT),
        tier: Tier::NEAREST,
    };
    codec.hold(viewer, gained, &mut chunks);
    chunks
}

fn finish(codec: &mut EntityCodec, tick: u64) -> Result<Vec<(ViewerId, Vec<Slots>)>> {
    let mut out = Vec::new();
    codec.finish_tick(tick, &mut out);
    let mut sent = Vec::new();
    for ViewerBytes { viewer, chunks } in out {
        let slots = equipment(&chunks)?;
        if !slots.is_empty() {
            sent.push((viewer, slots));
        }
    }
    Ok(sent)
}

#[test]
fn pld_eqp_003_004_the_bundle_holds_the_worn_slots_and_a_change_only_its_slots() {
    let (sword, helmet, boots) = (stack(5).unwrap(), stack(6).unwrap(), stack(7).unwrap());
    for subject in [spawn(SUBJECT, None), mob()] {
        let mut codec = EntityCodec::default();
        apply_events(
            &mut codec,
            0,
            vec![
                subject,
                worn(vec![
                    (EquipmentSlot::Head, helmet.clone()),
                    (EquipmentSlot::MainHand, sword.clone()),
                ]),
            ],
        );
        finish(&mut codec, 0).unwrap();
        let bundle = gain(&mut codec, FIRST);
        let all = vec![
            (EquipmentSlot::MainHand, sword.clone()),
            (EquipmentSlot::Head, helmet.clone()),
        ];
        assert_eq!(equipment(&bundle).unwrap(), std::slice::from_ref(&all));
        let [first, .., mut last, delimiter] = packets(&bundle)[..] else {
            panic!("a bundle");
        };
        assert_eq!(delimiter, first);
        assert_eq!(
            VarInt::decode(&mut last).unwrap().0,
            ClientboundSetEquipment::ID,
            "TRK-SPN-001: the equipment is the last packet of the bundle"
        );
        assert_eq!(finish(&mut codec, 1).unwrap(), []);

        apply_events(&mut codec, 2, vec![worn(all)]);
        assert_eq!(
            finish(&mut codec, 2).unwrap(),
            [],
            "the same stacks send nothing"
        );

        let next = vec![
            (EquipmentSlot::Head, helmet.clone()),
            (EquipmentSlot::Feet, boots.clone()),
        ];
        apply_events(&mut codec, 3, vec![worn(vec![]), worn(next.clone())]);
        assert_eq!(
            finish(&mut codec, 3).unwrap(),
            [(
                FIRST,
                vec![vec![
                    (EquipmentSlot::MainHand, WireStack::EMPTY),
                    (EquipmentSlot::Feet, boots.clone()),
                ]]
            )],
            "PLD-EQP-004: one packet with the changed slots, and an emptied slot is empty"
        );
        apply_events(
            &mut codec,
            4,
            vec![worn(vec![(EquipmentSlot::Feet, boots.clone())])],
        );
        assert_eq!(
            equipment(&gain(&mut codec, LATE)).unwrap(),
            [vec![(EquipmentSlot::Feet, boots.clone())]]
        );
        assert_eq!(
            finish(&mut codec, 4).unwrap(),
            [(FIRST, vec![vec![(EquipmentSlot::Head, WireStack::EMPTY)]])],
            "a viewer whose bundle holds the change gets it once"
        );

        apply_events(&mut codec, 5, vec![worn(vec![])]);
        finish(&mut codec, 5).unwrap();
        assert_eq!(
            equipment(&gain(&mut codec, LATE)).unwrap(),
            Vec::<Slots>::new(),
            "PLD-EQP-003: no stack, no packet"
        );
    }
}

#[test]
fn pld_eqp_003_a_new_entity_with_the_id_of_a_removed_one_wears_nothing() {
    for subject in [spawn(SUBJECT, None), mob()] {
        let mut codec = EntityCodec::default();
        let helmet = vec![(EquipmentSlot::Head, stack(6).unwrap())];
        apply_events(&mut codec, 0, vec![subject.clone(), worn(helmet)]);
        finish(&mut codec, 0).unwrap();
        let gone = SubjectEvent {
            subject: EntityId(SUBJECT),
            event: EntityEvent::Despawn,
        };
        apply_events(&mut codec, 1, vec![gone]);
        finish(&mut codec, 1).unwrap();

        apply_events(&mut codec, 2, vec![subject]);
        assert_eq!(
            equipment(&gain(&mut codec, FIRST)).unwrap(),
            Vec::<Slots>::new()
        );
    }
}

#[test]
fn pld_eqp_003_equipment_of_an_unknown_or_an_earlier_entity_does_not_reach_a_spawn() {
    let helmet = || worn(vec![(EquipmentSlot::Head, stack(6).unwrap())]);
    for subject in [spawn(SUBJECT, None), mob()] {
        for earlier in [vec![helmet()], vec![subject.clone(), helmet()]] {
            let mut codec = EntityCodec::default();
            apply_events(&mut codec, 0, earlier);
            finish(&mut codec, 0).unwrap();
            apply_events(&mut codec, 1, vec![subject.clone()]);
            finish(&mut codec, 1).unwrap();
            assert_eq!(
                equipment(&gain(&mut codec, FIRST)).unwrap(),
                Vec::<Slots>::new()
            );
        }
    }
}

#[test]
fn pld_eqp_003_an_entity_that_leaves_its_tile_in_the_tick_of_its_spawn_keeps_its_equipment() {
    let [low, high] = [TileKey::new(0, 0, 0), TileKey::new(1, 0, 0)];
    let helmet = vec![(EquipmentSlot::Head, stack(6).unwrap())];
    let on = |event| SubjectEvent {
        subject: EntityId(SUBJECT),
        event,
    };
    for subject in [spawn(SUBJECT, None), mob()] {
        let mut codec = EntityCodec::default();
        let arrives = vec![on(EntityEvent::Enter { from: high }), worn(helmet.clone())];
        let leaves = vec![subject, on(EntityEvent::Leave { to: low })];
        for (tile, events) in [(low, arrives), (high, leaves)] {
            codec.apply(0, &TileDelta { tile, events });
        }
        assert_eq!(
            equipment(&gain(&mut codec, FIRST)).unwrap(),
            std::slice::from_ref(&helmet)
        );
        assert_eq!(finish(&mut codec, 0).unwrap(), []);
        assert_eq!(
            equipment(&gain(&mut codec, LATE)).unwrap(),
            std::slice::from_ref(&helmet)
        );
    }
}
