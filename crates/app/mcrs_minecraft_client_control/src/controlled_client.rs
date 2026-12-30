use bevy_ecs::archetype::Archetypes;
use bevy_ecs::component::Components;
use bevy_ecs::entity::Entities;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::SystemParam;
use bevy_math::DVec3;
use bevy_window::CursorGrabMode;
use bevy_window::CursorOptions;
use bevy_window::PrimaryWindow;
use bevy_window::Window;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_chat_message::MAX_INPUT;
use mcrs_minecraft_chat_message::Outgoing;
use mcrs_minecraft_chat_message::Signing;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::{
    FoodLevel, LocalMotion, MovementInput, PlayerLoad, local_dimensions,
};
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer};
use mcrs_minecraft_client_world::SendChat;
use mcrs_minecraft_client_world::attack_input::AttackInput;
use mcrs_minecraft_client_world::block_target;
use mcrs_minecraft_client_world::block_target::Reach;
use mcrs_minecraft_client_world::frame_target::AimTargets;
use mcrs_minecraft_client_world::hotbar_sync::SelectSlot;
use mcrs_minecraft_client_world::scripted_input::ScriptedInput;
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_section::SectionSearch;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{ClientEntity, entity_box};
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_motion_state::{OnGround, Rotation, Transform};
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::BlockPos;
use mcrs_voxel::ColumnPos;

use crate::reply;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuiScale(pub u32);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meshed(pub bool);

pub(crate) const TERRAIN_RADIUS: i32 = 2;

pub(crate) const MAX_ENTITIES: usize = 32;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct OwnPlayer {
    entity: Entity,
    transform: &'static mut Transform,
    motion: Option<&'static LocalMotion>,
    on_ground: Option<&'static OnGround>,
    attributes: Option<&'static Attributes>,
    health: Option<&'static Health>,
    food: Option<&'static FoodLevel>,
    mode: Option<&'static PlayerGameMode>,
    slot: Option<&'static Selected>,
    load: Option<&'static PlayerLoad>,
}

#[derive(SystemParam)]
pub(crate) struct ControlledClient<'w, 's> {
    joined: Query<'w, 's, (), With<JoinedGame>>,
    player: Query<'w, 's, OwnPlayer, With<LocalPlayer>>,
    targets: AimTargets<'w, 's>,
    search: SectionSearch<'w, 's>,
    columns: Option<Res<'w, ColumnStore>>,
    blocks: Option<Res<'w, Blocks>>,
    meshed: Option<Res<'w, Meshed>>,
    scripted: Option<ResMut<'w, ScriptedInput>>,
    chat: Option<ResMut<'w, Messages<SendChat>>>,
    select: Option<ResMut<'w, Messages<SelectSlot>>>,
    window: Query<'w, 's, (&'static Window, Option<&'static CursorOptions>), With<PrimaryWindow>>,
    screens: Option<Res<'w, ScreenStack>>,
    gui_scale: Option<Res<'w, GuiScale>>,
    spawned: &'w Entities,
    archetypes: &'w Archetypes,
    components: &'w Components,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Missing {
    Player,
    Entity,
    Block,
    Slot,
    Chat,
    EmptyMessage,
    LongMessage,
    Window,
}

impl Missing {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Player => "the own player is not in the world yet",
            Self::Entity => "no entity with that network id",
            Self::Block => "the block is not loaded",
            Self::Slot => "the own player has no hotbar yet",
            Self::Chat => "this client has no chat",
            Self::EmptyMessage => "the message is empty",
            Self::LongMessage => "the message is longer than 256 characters",
            Self::Window => "this client has no window to take keys and pointer input",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Button {
    Up,
    Click,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chat {
    Chat,
    Command,
}

impl ControlledClient<'_, '_> {
    pub(crate) fn ready(&self) -> reply::Ready {
        let joined = !self.joined.is_empty();
        let player = self.player.single().ok().filter(|_| joined);
        let placed = player
            .as_ref()
            .is_some_and(|player| player.load == Some(&PlayerLoad::Loaded));
        let terrain = placed
            && player.is_some_and(|player| {
                let center = ColumnPos::from(player.transform.translation);
                self.columns.as_deref().is_some_and(|columns| {
                    center
                        .square(TERRAIN_RADIUS)
                        .all(|column| columns.holds(column))
                })
            });
        let meshing = match self.meshed.as_deref() {
            None => reply::Meshing::NotRendered,
            Some(Meshed(false)) => reply::Meshing::Pending,
            Some(Meshed(true)) => reply::Meshing::Done,
        };
        reply::Ready {
            joined,
            placed,
            terrain,
            meshing,
        }
    }

    pub(crate) fn player(&self) -> Result<reply::PlayerState, Missing> {
        let player = self.player.single().map_err(|_| Missing::Player)?;
        let translation = player.transform.translation;
        Ok(reply::PlayerState {
            x: translation.x,
            y: translation.y,
            z: translation.z,
            yaw: player.transform.rotation.yaw(),
            pitch: player.transform.rotation.pitch(),
            health: player.health.map(|health| health.state().health),
            food: player.food.map(|food| food.food),
            game_mode: player.mode.map(|mode| mode.0.name().to_owned()),
            on_ground: player.on_ground.is_some_and(|on_ground| on_ground.0),
            slot: player.slot.map(|slot| slot.0),
        })
    }

    pub(crate) fn target(&mut self) -> Result<reply::Target, Missing> {
        let player = self.player.single().map_err(|_| Missing::Player)?;
        let position = player.transform.translation;
        let pick = match (
            player
                .attributes
                .map(Attributes::instances)
                .and_then(Reach::from_instances),
            self.blocks.as_deref(),
            self.columns.as_deref(),
        ) {
            (Some(reach), Some(blocks), Some(columns)) => self.targets.pick(
                player.entity,
                player.transform,
                player.motion,
                player.attributes,
                reach,
                blocks,
                columns,
            ),
            _ => None,
        };
        Ok(match pick {
            None => reply::Target::None,
            Some(block_target::Target::Entity(hit)) => {
                self.targets.entities.get(hit.entity).map_or(
                    reply::Target::None,
                    |(_, client, transform, _, _, &kind)| {
                        reply::Target::Entity(entity_state(client, kind, transform, position))
                    },
                )
            }
            Some(block_target::Target::Block(hit)) => reply::Target::Block {
                block: self.block(hit.pos)?,
                face: hit.face.name().to_owned(),
            },
        })
    }

    pub(crate) fn entities(&self, radius: f64) -> Result<Vec<reply::EntityState>, Missing> {
        let position = self
            .player
            .single()
            .map_err(|_| Missing::Player)?
            .transform
            .translation;
        let mut entities = Vec::new();
        let reach = DVec3::splat(radius);
        self.search
            .entities_of_sections_in(position - reach, position + reach, |entity| {
                if let Ok((_, client, transform, _, _, &kind)) = self.targets.entities.get(entity) {
                    let state = entity_state(client, kind, transform, position);
                    if state.distance <= radius {
                        entities.push(state);
                    }
                }
            });
        entities.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        entities.truncate(MAX_ENTITIES);
        Ok(entities)
    }

    pub(crate) fn block(&self, pos: BlockPos) -> Result<reply::BlockState, Missing> {
        let (Some(columns), Some(blocks)) = (self.columns.as_deref(), self.blocks.as_deref())
        else {
            return Err(Missing::Block);
        };
        let state = columns.block(pos).map_err(|_| Missing::Block)?;
        let block = blocks.owner(state).ok_or(Missing::Block)?;
        Ok(reply::BlockState {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            block: block.identifier.as_str().to_owned(),
            state: state.number(),
        })
    }

    pub(crate) fn look(&mut self, yaw: f32, pitch: f32) -> Result<(), Missing> {
        let mut player = self.player.single_mut().map_err(|_| Missing::Player)?;
        let rotation = Rotation::new(yaw, pitch);
        player
            .transform
            .reborrow()
            .map_unchanged(|transform| &mut transform.rotation)
            .set_if_neq(rotation);
        Ok(())
    }

    pub(crate) fn look_at(&mut self, point: DVec3) -> Result<(), Missing> {
        let player = self.player.single().map_err(|_| Missing::Player)?;
        let eye =
            local_dimensions(player.motion, player.attributes).eye(player.transform.translation);
        let to = point - eye;
        let yaw = (-to.x).atan2(to.z).to_degrees() as f32;
        let pitch = (-to.y).atan2(to.x.hypot(to.z)).to_degrees() as f32;
        self.look(yaw, pitch)
    }

    pub(crate) fn look_at_entity(&mut self, network_id: i32) -> Result<(), Missing> {
        let center = self
            .targets
            .entities
            .iter()
            .find(|(_, client, ..)| client.network_id == network_id)
            .map(|(_, _, transform, _, (form, ticks), &kind)| {
                let bounds = entity_box(kind, form.into(), ticks, transform.translation);
                bounds.min.midpoint(bounds.max)
            })
            .ok_or(Missing::Entity)?;
        self.look_at(center)
    }

    pub(crate) fn select_slot(&mut self, slot: u8) -> Result<(), Missing> {
        let player = self.player.single().map_err(|_| Missing::Player)?;
        player.slot.ok_or(Missing::Slot)?;
        let requests = self.select.as_mut().ok_or(Missing::Slot)?;
        requests.write(SelectSlot::Slot(slot));
        Ok(())
    }

    pub(crate) fn has_window(&self) -> bool {
        !self.window.is_empty()
    }

    pub(crate) fn screen(&self) -> Result<reply::ScreenState, Missing> {
        let (window, cursor) = self.window.single().map_err(|_| Missing::Window)?;
        let cursor = match cursor.map(|cursor| cursor.grab_mode) {
            None | Some(CursorGrabMode::None) => reply::CursorGrab::Free,
            Some(CursorGrabMode::Confined) => reply::CursorGrab::Confined,
            Some(CursorGrabMode::Locked) => reply::CursorGrab::Locked,
        };
        let mut stack: Vec<Entity> = self
            .screens
            .as_deref()
            .map(|screens| screens.iter().collect())
            .unwrap_or_default();
        stack.reverse();
        Ok(reply::ScreenState {
            screens: stack
                .into_iter()
                .map(|entity| reply::OpenScreen {
                    entity: entity.to_bits(),
                    components: self.component_names(entity),
                })
                .collect(),
            cursor,
            width: window.physical_width(),
            height: window.physical_height(),
            gui_scale: self.gui_scale.as_deref().map(|scale| scale.0),
        })
    }

    fn component_names(&self, entity: Entity) -> Vec<String> {
        let Some(archetype) = self
            .spawned
            .get_spawned(entity)
            .ok()
            .and_then(|location| self.archetypes.get(location.archetype_id))
        else {
            return Vec::new();
        };
        archetype
            .components()
            .iter()
            .filter_map(|&id| self.components.get_name(id))
            .map(|name| name.shortname().to_string())
            .collect()
    }

    pub(crate) fn hold(&mut self, keys: MovementInput) {
        if let Some(scripted) = self.scripted.as_mut() {
            let movement = ScriptedInput {
                movement: keys,
                ..**scripted
            };
            scripted.set_if_neq(movement);
        }
    }

    pub(crate) fn press(&mut self, button: Button) {
        let attack = AttackInput {
            presses: u32::from(button == Button::Click),
            down: button != Button::Up,
            screen_open: false,
        };
        if let Some(scripted) = self.scripted.as_mut() {
            let pressed = ScriptedInput {
                attack,
                ..**scripted
            };
            scripted.set_if_neq(pressed);
        }
    }

    pub(crate) fn release(&mut self) {
        if let Some(scripted) = self.scripted.as_mut() {
            scripted.set_if_neq(ScriptedInput::default());
        }
    }

    pub(crate) fn send(&mut self, text: &str, kind: Chat) -> Result<(), Missing> {
        let chat = self.chat.as_mut().ok_or(Missing::Chat)?;
        let mut line = String::new();
        mcrs_minecraft_chat_message::normalize(text, &mut line);
        if line.is_empty() {
            return Err(Missing::EmptyMessage);
        }
        if kind == Chat::Chat && line.encode_utf16().count() > MAX_INPUT {
            return Err(Missing::LongMessage);
        }
        chat.write(SendChat(match kind {
            Chat::Chat => Outgoing::Chat(line),
            Chat::Command => Outgoing::Command {
                line,
                signing: Signing::Unsigned,
            },
        }));
        Ok(())
    }
}

fn entity_state(
    client: &ClientEntity,
    kind: EntityType,
    transform: &Transform,
    from: DVec3,
) -> reply::EntityState {
    let position = transform.translation;
    reply::EntityState {
        id: client.network_id,
        kind: kind.as_static_str().to_owned(),
        x: position.x,
        y: position.y,
        z: position.z,
        distance: position.distance(from),
    }
}
