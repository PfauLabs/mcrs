use bevy_app::{App, Plugin};
use mcrs_minecraft_entity_kind::HeadLimits;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{CustomName, Invisible, NameVisible, OnFire};
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_protocol_field::entity_data_index as index;

use crate::EntityDataAppExt;
use crate::armor_stand_values::{
    BodyPose, HeadPose, LeftArmPose, LeftLegPose, Marker, NoBasePlate, RightArmPose, RightLegPose,
    ShowArms, Small,
};
use crate::display_values::{
    Billboard, Brightness, CullingHeight, CullingWidth, DisplayScale, InterpolationDuration,
    InterpolationStart, ItemDisplayContext, LeftRotation, OutlineColor, RightRotation,
    ShadowRadius, ShadowStrength, ShownBlock, ShownItem, TeleportDuration, Translation, ViewRange,
};
use crate::interaction_values::{InteractionHeight, InteractionResponse, InteractionWidth};
use crate::item_frame_values::{Front, ItemRotation};
use crate::mob_values::{Climbing, LeftHanded, NoAi};
use crate::shared_values::Glowing;
use crate::text_display_values::{
    DefaultBackground, DisplayText, LineWidth, SeeThrough, TextAlignment, TextBackground,
    TextOpacity, TextShadow,
};

const DISPLAYS: [EntityType; 3] = [
    EntityType::TextDisplay,
    EntityType::BlockDisplay,
    EntityType::ItemDisplay,
];

#[derive(Clone, Copy, Debug, Default)]
pub struct EntityDataPlugin;

impl Plugin for EntityDataPlugin {
    fn build(&self, app: &mut App) {
        app.entity_data(EntityType::ALL)
            .bit::<OnFire>(index::SHARED_FLAGS)
            .bit::<Invisible>(index::SHARED_FLAGS)
            .bit::<Glowing>(index::SHARED_FLAGS)
            .entry::<CustomName>(index::CUSTOM_NAME)
            .entry::<NameVisible>(index::NAME_VISIBLE);
        app.entity_data(&DISPLAYS)
            .restart::<InterpolationStart>(index::DISPLAY_INTERPOLATION_START)
            .entry::<InterpolationDuration>(index::DISPLAY_INTERPOLATION_DURATION)
            .entry::<TeleportDuration>(index::DISPLAY_TELEPORT_DURATION)
            .entry::<Translation>(index::DISPLAY_TRANSLATION)
            .entry::<DisplayScale>(index::DISPLAY_SCALE)
            .entry::<LeftRotation>(index::DISPLAY_LEFT_ROTATION)
            .entry::<RightRotation>(index::DISPLAY_RIGHT_ROTATION)
            .entry::<Billboard>(index::DISPLAY_BILLBOARD)
            .entry::<Brightness>(index::DISPLAY_BRIGHTNESS)
            .entry::<ViewRange>(index::DISPLAY_VIEW_RANGE)
            .entry::<ShadowRadius>(index::DISPLAY_SHADOW_RADIUS)
            .entry::<ShadowStrength>(index::DISPLAY_SHADOW_STRENGTH)
            .entry::<CullingWidth>(index::DISPLAY_CULLING_WIDTH)
            .entry::<CullingHeight>(index::DISPLAY_CULLING_HEIGHT)
            .entry::<OutlineColor>(index::DISPLAY_OUTLINE_COLOR);
        app.entity_data(&[EntityType::BlockDisplay])
            .entry::<ShownBlock>(index::BLOCK_DISPLAY_BLOCK);
        app.entity_data(&[EntityType::ItemDisplay])
            .entry::<ShownItem>(index::ITEM_DISPLAY_ITEM)
            .entry::<ItemDisplayContext>(index::ITEM_DISPLAY_CONTEXT);
        app.entity_data(&[EntityType::TextDisplay])
            .entry::<DisplayText>(index::TEXT_DISPLAY_TEXT)
            .entry::<LineWidth>(index::TEXT_DISPLAY_LINE_WIDTH)
            .entry::<TextBackground>(index::TEXT_DISPLAY_BACKGROUND)
            .entry::<TextOpacity>(index::TEXT_DISPLAY_OPACITY)
            .bit::<TextShadow>(index::TEXT_DISPLAY_FLAGS)
            .bit::<SeeThrough>(index::TEXT_DISPLAY_FLAGS)
            .bit::<DefaultBackground>(index::TEXT_DISPLAY_FLAGS)
            .bit::<TextAlignment>(index::TEXT_DISPLAY_FLAGS);
        app.entity_data(&[EntityType::Interaction])
            .entry::<InteractionWidth>(index::INTERACTION_WIDTH)
            .entry::<InteractionHeight>(index::INTERACTION_HEIGHT)
            .entry::<InteractionResponse>(index::INTERACTION_RESPONSE);
        app.entity_data(&[EntityType::ItemFrame, EntityType::GlowItemFrame])
            .entry::<Front>(index::ITEM_FRAME_FRONT)
            .spawn_data_from(index::ITEM_FRAME_FRONT)
            .entry::<ShownItem>(index::ITEM_FRAME_ITEM)
            .entry::<ItemRotation>(index::ITEM_FRAME_ROTATION);
        app.entity_data(&[EntityType::ArmorStand])
            .bit::<Small>(index::ARMOR_STAND_FLAGS)
            .bit::<ShowArms>(index::ARMOR_STAND_FLAGS)
            .bit::<NoBasePlate>(index::ARMOR_STAND_FLAGS)
            .bit::<Marker>(index::ARMOR_STAND_FLAGS)
            .entry::<HeadPose>(index::ARMOR_STAND_HEAD)
            .entry::<BodyPose>(index::ARMOR_STAND_BODY)
            .entry::<LeftArmPose>(index::ARMOR_STAND_LEFT_ARM)
            .entry::<RightArmPose>(index::ARMOR_STAND_RIGHT_ARM)
            .entry::<LeftLegPose>(index::ARMOR_STAND_LEFT_LEG)
            .entry::<RightLegPose>(index::ARMOR_STAND_RIGHT_LEG);
        let mobs: Vec<EntityType> = EntityType::ALL
            .iter()
            .copied()
            .filter(|&kind| HeadLimits::of(kind).is_some())
            .collect();
        app.entity_data(&mobs)
            .bit::<NoAi>(index::MOB_FLAGS)
            .bit::<LeftHanded>(index::MOB_FLAGS);
        app.entity_data(&[EntityType::Spider, EntityType::CaveSpider])
            .bit::<Climbing>(index::CLIMB_FLAGS);
        app.entity_data(&[EntityType::Wolf])
            .entry::<Anger>(index::WOLF_ANGER_END);
    }
}
