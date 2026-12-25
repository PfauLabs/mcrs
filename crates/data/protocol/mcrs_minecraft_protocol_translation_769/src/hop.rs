use core::convert::identity;

use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::configuration_clientbound as newer_configuration;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as newer;
use mcrs_minecraft_protocol_serverbound::packet_ids::v769::configuration_serverbound as older_configuration;
use mcrs_minecraft_protocol_serverbound::packet_ids::v769::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_rules::{
    Handled, HookRow, Hooks, Hop, LevelEvents, NodeChecks, advancements_packet, award_stats_merged,
    bare_creative_slot_packet, block_entity_data, command_tree, dropped, explode, item_cooldown,
    level_event, level_particles, map_explosion_without_blocks, map_particle, no_known_packs,
    section_blocks_update, sound, stop_sound, suggestion_name, update_tags,
};

use crate::data::KEY_SUBSTITUTES;
use crate::saved::HOVERS;
use crate::stack::{RULES, advancements_tail};
use crate::state::State;
use crate::{block_entity, chunk, clientbound, commands, configuration, entity, serverbound};

pub static HOP: Hop<State> = Hop {
    protocol: PROTOCOL_1_21_4,
    session: &[
        newer::ADD_ENTITY,
        newer::BUNDLE_DELIMITER,
        newer::ENTITY_POSITION_SYNC,
        newer::MOVE_ENTITY_POS,
        newer::MOVE_ENTITY_POS_ROT,
        newer::MOVE_ENTITY_ROT,
        newer::MOVE_MINECART_ALONG_TRACK,
        newer::REMOVE_ENTITIES,
        newer::SET_ENTITY_DATA,
        newer::SET_ENTITY_MOTION,
        newer::SET_EQUIPMENT,
        newer::TELEPORT_ENTITY,
    ],
    hovers: &HOVERS,
    stacks: &RULES,
    down: Hooks {
        phases: &[],
        packets: DOWN,
    },
    up: Hooks {
        phases: &[],
        packets: UP,
    },
};

const _: () = assert!(HOP.unique(), "a key of the hop 769 table has two rules");

const DOWN: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        newer_configuration::REGISTRY_DATA,
        configuration::registry,
    ),
    HookRow::new(
        Phase::Configuration,
        newer_configuration::UPDATE_TAGS,
        |c, f| update_tags(c, f, &configuration::ADDED_TAGS),
    ),
    HookRow::play(newer::UPDATE_TAGS, |c, f| {
        update_tags(c, f, &configuration::ADDED_TAGS)
    }),
    HookRow::play(newer::LOGIN, |c, f| {
        c.session.enter_login(f.body)?;
        Ok(Handled::Pass)
    }),
    HookRow::play(newer::RESPAWN, |c, f| {
        c.session.enter_respawn(f.body)?;
        Ok(Handled::Pass)
    }),
    HookRow::play(newer::LEVEL_CHUNK_WITH_LIGHT, chunk::level_chunk),
    HookRow::play(newer::CHUNKS_BIOMES, chunk::chunks_biomes),
    HookRow::play(newer::BLOCK_ENTITY_DATA, |c, f| {
        let target = c.target()?;
        block_entity_data(
            c.hop,
            c.session,
            target,
            block_entity::down,
            f.body,
            &mut c.out,
        )
    }),
    HookRow::play(newer::SECTION_BLOCKS_UPDATE, section_blocks_update),
    HookRow::play(newer::LEVEL_EVENT, |c, f| {
        level_event(c, f, LevelEvents::UNCHANGED)
    }),
    HookRow::play(newer::EXPLODE, |c, f| {
        explode(c, f, |stacks, e| {
            map_explosion_without_blocks(stacks, &KEY_SUBSTITUTES, e, |s, e| RULES.down(s, e))
        })
    }),
    HookRow::play(newer::LEVEL_PARTICLES, |c, f| {
        level_particles(c, f, |stacks, e| {
            map_particle(stacks, e, |s, e| RULES.down(s, e))
        })
    }),
    HookRow::play(newer::SOUND, |c, f| sound(c, f, &KEY_SUBSTITUTES, identity)),
    HookRow::play(newer::SOUND_ENTITY, |c, f| {
        sound(c, f, &KEY_SUBSTITUTES, identity)
    }),
    HookRow::play(newer::STOP_SOUND, |c, f| {
        stop_sound(c, f, &KEY_SUBSTITUTES, identity)
    }),
    HookRow::play(newer::COOLDOWN, |c, f| {
        item_cooldown(c, f, &KEY_SUBSTITUTES)
    }),
    HookRow::play(newer::AWARD_STATS, award_stats_merged),
    HookRow::play(newer::COMMANDS, |c, f| {
        command_tree(c, f, NodeChecks::Lenient, commands::parser, suggestion_name)
    }),
    HookRow::play(newer::TEST_INSTANCE_BLOCK_STATUS, dropped),
    HookRow::play(newer::PLAYER_CHAT, clientbound::player_chat),
    HookRow::play(newer::SET_PLAYER_TEAM, clientbound::player_team),
    HookRow::play(newer::ADD_ENTITY, entity::add_entity),
    HookRow::play(newer::BUNDLE_DELIMITER, entity::release_held_orb),
    HookRow::play(newer::REMOVE_ENTITIES, entity::remove_entities),
    HookRow::play(newer::ENTITY_POSITION_SYNC, entity::position_sync),
    HookRow::play(newer::MOVE_ENTITY_POS, entity::relative_move),
    HookRow::play(newer::MOVE_ENTITY_POS_ROT, entity::relative_move),
    HookRow::play(newer::MOVE_ENTITY_ROT, entity::turn),
    HookRow::play(newer::MOVE_MINECART_ALONG_TRACK, entity::minecart_move),
    HookRow::play(newer::TELEPORT_ENTITY, entity::teleport),
    HookRow::play(newer::SET_ENTITY_MOTION, entity::motion),
    HookRow::play(newer::SET_ENTITY_DATA, entity::entity_data),
    HookRow::play(newer::SET_EQUIPMENT, entity::set_equipment),
    HookRow::play(newer::UPDATE_ADVANCEMENTS, |c, f| {
        advancements_packet(c, f, &RULES, advancements_tail)
    }),
];

const UP: &[HookRow<State>] = &[
    HookRow::new(
        Phase::Configuration,
        older_configuration::SELECT_KNOWN_PACKS,
        no_known_packs,
    ),
    HookRow::play(older::CHAT, serverbound::signed_chat),
    HookRow::play(older::CHAT_COMMAND_SIGNED, serverbound::signed_chat),
    HookRow::play(older::CONTAINER_CLICK, serverbound::container_click),
    HookRow::play(older::CONTAINER_CLOSE, serverbound::container_close),
    HookRow::play(older::SET_CREATIVE_MODE_SLOT, |c, f| {
        bare_creative_slot_packet(c, f, &RULES)
    }),
];
