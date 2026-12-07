use crate::EntityTypeSet;
use crate::Identifier;
use crate::SoundEventRef;
use crate::entity_form::EntityForm;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Equippable {
    pub slot: EquippableSlot,
    pub equip_sound: Option<SoundEventRef>,
    pub asset_id: Option<Identifier>,
    pub camera_overlay: Option<Identifier>,
    pub allowed_entities: Option<EntityTypeSet>,
    pub dispensable: bool,
    pub swappable: bool,
    pub damage_on_hurt: bool,
    pub equip_on_interact: bool,
    pub can_be_sheared: bool,
    pub shearing_sound: Option<SoundEventRef>,
}

impl Equippable {
    #[must_use]
    pub const fn new(slot: EquippableSlot) -> Self {
        Self {
            slot,
            equip_sound: None,
            asset_id: None,
            camera_overlay: None,
            allowed_entities: None,
            dispensable: true,
            swappable: true,
            damage_on_hurt: true,
            equip_on_interact: false,
            can_be_sheared: false,
            shearing_sound: None,
        }
    }
}

impl EntityForm for Equippable {
    fn borrow_static(&'static self) -> Self {
        Self {
            slot: self.slot,
            equip_sound: self.equip_sound.clone(),
            asset_id: self.asset_id.as_ref().map(Identifier::borrow_static),
            camera_overlay: self.camera_overlay.as_ref().map(Identifier::borrow_static),
            allowed_entities: self
                .allowed_entities
                .as_ref()
                .map(EntityTypeSet::borrow_static),
            shearing_sound: self.shearing_sound.clone(),
            ..*self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EquippableSlot {
    Mainhand,
    Feet,
    Legs,
    Chest,
    Head,
    Offhand,
    Body,
    Saddle,
}

impl EquippableSlot {
    pub const ALL: [Self; 8] = [
        Self::Mainhand,
        Self::Feet,
        Self::Legs,
        Self::Chest,
        Self::Head,
        Self::Offhand,
        Self::Body,
        Self::Saddle,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mainhand => "mainhand",
            Self::Feet => "feet",
            Self::Legs => "legs",
            Self::Chest => "chest",
            Self::Head => "head",
            Self::Offhand => "offhand",
            Self::Body => "body",
            Self::Saddle => "saddle",
        }
    }
}
