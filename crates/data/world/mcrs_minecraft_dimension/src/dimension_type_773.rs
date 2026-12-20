use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_dimension_key::dimension_type_keys;
use mcrs_minecraft_resource::ResourceLocation;

use crate::Skybox;

pub const NETHER_FIXED_TIME_773: i64 = 18000;
pub const OTHER_FIXED_TIME_773: i64 = 6000;

impl Skybox {
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "overworld" => Some(Skybox::Overworld),
            "none" => Some(Skybox::None),
            "end" => Some(Skybox::End),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effects773 {
    Overworld,
    TheNether,
    TheEnd,
}

impl Effects773 {
    #[must_use]
    pub const fn of(skybox: Skybox, cardinal_light: CardinalLight) -> Self {
        match (skybox, cardinal_light) {
            (Skybox::End, _) => Effects773::TheEnd,
            (Skybox::None, CardinalLight::Nether) => Effects773::TheNether,
            _ => Effects773::Overworld,
        }
    }

    #[must_use]
    pub const fn location(self) -> ResourceLocation<'static> {
        match self {
            Effects773::Overworld => dimension_type_keys::OVERWORLD.location(),
            Effects773::TheNether => dimension_type_keys::THE_NETHER.location(),
            Effects773::TheEnd => dimension_type_keys::THE_END.location(),
        }
    }

    #[must_use]
    pub const fn fixed_time(self) -> i64 {
        match self {
            Effects773::TheNether => NETHER_FIXED_TIME_773,
            _ => OTHER_FIXED_TIME_773,
        }
    }
}

#[must_use]
pub const fn natural_773(skybox: Skybox) -> bool {
    matches!(skybox, Skybox::Overworld)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VanillaFlags773 {
    pub bed_works: bool,
    pub respawn_anchor_works: bool,
    pub has_raids: bool,
}

const OVERWORLD_FLAGS_773: VanillaFlags773 = VanillaFlags773 {
    bed_works: true,
    respawn_anchor_works: false,
    has_raids: true,
};

#[must_use]
pub fn vanilla_flags_773(key: &str) -> Option<VanillaFlags773> {
    let is = |candidate: ResourceLocation<'static>| candidate == key;
    if is(dimension_type_keys::OVERWORLD.location())
        || is(dimension_type_keys::OVERWORLD_CAVES.location())
    {
        Some(OVERWORLD_FLAGS_773)
    } else if is(dimension_type_keys::THE_NETHER.location()) {
        Some(VanillaFlags773 {
            bed_works: false,
            respawn_anchor_works: true,
            has_raids: false,
        })
    } else if is(dimension_type_keys::THE_END.location()) {
        Some(VanillaFlags773 {
            bed_works: false,
            respawn_anchor_works: false,
            has_raids: true,
        })
    } else {
        None
    }
}
