use bevy_app::{App, Plugin};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity_data_index as index;

use crate::EntityDataAppExt;
use crate::display_values::{
    Billboard, Brightness, CullingHeight, CullingWidth, DisplayScale, InterpolationDuration,
    InterpolationStart, ItemDisplayContext, LeftRotation, OutlineColor, RightRotation,
    ShadowRadius, ShadowStrength, ShownBlock, ShownItem, TeleportDuration, Translation, ViewRange,
};
use crate::shared_values::{CustomName, Glowing, Invisible, NameVisible};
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
            .bits::<(Invisible, Glowing)>(index::SHARED_FLAGS)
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
            .bits::<(TextShadow, SeeThrough, DefaultBackground, TextAlignment)>(
                index::TEXT_DISPLAY_FLAGS,
            );
    }
}
