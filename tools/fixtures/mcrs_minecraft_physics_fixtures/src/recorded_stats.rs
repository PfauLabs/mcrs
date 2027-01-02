use std::collections::BTreeMap;

use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_attribute_key::{AttributeModifier, ModifierOperation};
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::{
    AttributeError, AttributeInstances, InstanceEdit, InstanceModifier,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Debug)]
pub struct RecordedStats {
    pub attributes: AttributeInstances,
    effects: BTreeMap<MobEffect, u8>,
}

impl RecordedStats {
    #[must_use]
    pub fn of_player() -> Option<Self> {
        Some(Self {
            attributes: AttributeInstances::new(attribute_bases(EntityType::Player)?),
            effects: BTreeMap::new(),
        })
    }

    pub fn set_attribute(
        &mut self,
        recorded: &mcrs_minecraft_client_ticks::Attribute,
    ) -> Result<(), String> {
        let Some(attribute) = Attribute::read(&recorded.name) else {
            return Ok(());
        };
        let refused = |error: AttributeError| error.to_string();
        let _ = self
            .attributes
            .clear_modifiers(attribute)
            .map_err(refused)?;
        let modifiers = recorded.modifiers.iter().filter_map(|modifier| {
            Some(InstanceModifier::transient(&AttributeModifier {
                id: ResourceLocation::read(&modifier.id).ok()?,
                amount: modifier.amount,
                operation: ModifierOperation::try_from(modifier.operation).ok()?,
            }))
        });
        let edits = std::iter::once(InstanceEdit::SetBase(recorded.base))
            .chain(modifiers.map(InstanceEdit::Put));
        for edit in edits {
            let _ = self.attributes.apply(attribute, &edit).map_err(refused)?;
        }
        Ok(())
    }

    pub fn set_effect(&mut self, recorded: &mcrs_minecraft_client_ticks::Effect) -> MotionEffects {
        if let Some(effect) = MobEffect::read(&recorded.name) {
            self.effects.insert(effect, recorded.amplifier);
        }
        self.motion_effects()
    }

    pub fn remove_effect(&mut self, name: &str) -> MotionEffects {
        if let Some(effect) = MobEffect::read(name) {
            self.effects.remove(&effect);
        }
        self.motion_effects()
    }

    fn motion_effects(&self) -> MotionEffects {
        MotionEffects::of(
            self.effects
                .iter()
                .map(|(&effect, &amplifier)| (effect, amplifier)),
        )
    }
}
