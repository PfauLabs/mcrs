use std::io::Write;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{NodeId, Shape};
use mcrs_minecraft_protocol::wire::{Error, Result};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_resource::ResourceLocation;

pub(crate) struct Modifier {
    pub(crate) attribute: &'static str,
    pub(crate) id: &'static str,
    pub(crate) amount: f64,
    pub(crate) operation: &'static str,
    pub(crate) slot: &'static str,
}

pub(crate) enum HiddenValue {
    Modifiers(&'static [Modifier]),
    Song(&'static str),
}

pub(crate) struct HiddenDefault {
    pub(crate) item: u32,
    pub(crate) component: &'static str,
    pub(crate) value: HiddenValue,
}

impl HiddenDefault {
    pub(crate) fn value_of(
        table: &'static [Self],
        item: u32,
        component: DataComponentType,
    ) -> Option<&'static HiddenValue> {
        table
            .iter()
            .find(|row| row.item == item && row.component == component.as_static_str())
            .map(|row| &row.value)
    }
}

pub(crate) const HIDE_TOOLTIP: &str = "minecraft:hide_tooltip";
pub(crate) const HIDE_ADDITIONAL_TOOLTIP: &str = "minecraft:hide_additional_tooltip";

const NO_ID: &str = "the older release has no id for a default component";

pub(crate) const FLAGGED: [DataComponentType; 9] = [
    DataComponentType::Unbreakable,
    DataComponentType::Enchantments,
    DataComponentType::StoredEnchantments,
    DataComponentType::CanPlaceOn,
    DataComponentType::CanBreak,
    DataComponentType::AttributeModifiers,
    DataComponentType::DyedColor,
    DataComponentType::Trim,
    DataComponentType::JukeboxPlayable,
];

const ADDITIONAL: [DataComponentType; 17] = [
    DataComponentType::BannerPatterns,
    DataComponentType::Bees,
    DataComponentType::BlockEntityData,
    DataComponentType::BlockState,
    DataComponentType::BundleContents,
    DataComponentType::ChargedProjectiles,
    DataComponentType::Container,
    DataComponentType::ContainerLoot,
    DataComponentType::FireworkExplosion,
    DataComponentType::Fireworks,
    DataComponentType::Instrument,
    DataComponentType::MapId,
    DataComponentType::PaintingVariant,
    DataComponentType::PotDecorations,
    DataComponentType::PotionContents,
    DataComponentType::TropicalFishPattern,
    DataComponentType::WrittenBookContent,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Types(u128);

impl Types {
    pub(crate) fn additional(newer: &Layouts) -> Self {
        let mut types = Self::default();
        if let Some(order) = newer.data_component_types {
            for id in ADDITIONAL.iter().filter_map(|key| order.id(*key)) {
                types.insert(id);
            }
        }
        types
    }

    pub(crate) fn insert(&mut self, id: u32) {
        self.0 |= 1u128.checked_shl(id).unwrap_or(0);
    }

    pub(crate) fn contains(self, id: u32) -> bool {
        1u128.checked_shl(id).is_some_and(|bit| self.0 & bit != 0)
    }

    pub(crate) fn meets(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub(crate) fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(crate) fn iter(self) -> impl Iterator<Item = u32> {
        (0..u128::BITS).filter(move |id| self.contains(*id))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Display {
    pub(crate) hides_all: bool,
    pub(crate) hidden: Types,
}

impl Decode<'_> for Display {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let hides_all = bool::decode(r)?;
        let mut hidden = Types::default();
        for _ in 0..VarInt::decode(r)?.0 {
            let id = VarInt::decode(r)?.0;
            hidden.insert(u32::try_from(id).map_err(|_| Error::invalid("a negative type id"))?);
        }
        Ok(Self { hides_all, hidden })
    }
}

impl Encode for Display {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.hides_all.encode(&mut w)?;
        var_int(self.hidden.0.count_ones())?.encode(&mut w)?;
        self.hidden
            .iter()
            .try_for_each(|id| var_int(id)?.encode(&mut w))
    }
}

fn var_int(id: u32) -> Result<VarInt> {
    i32::try_from(id)
        .map(VarInt)
        .map_err(|_| Error::invalid(NO_ID))
}

pub(crate) struct HiddenEntry {
    older: &'static Layouts,
    component: u32,
    default: &'static HiddenValue,
}

impl HiddenEntry {
    pub(crate) fn of(
        older: &'static Layouts,
        component: DataComponentType,
        default: &'static HiddenValue,
    ) -> Option<Self> {
        Some(Self {
            older,
            component: older.data_component_types?.id(component)?,
            default,
        })
    }

    fn modifiers(&self, modifiers: &[Modifier], mut w: impl Write) -> Result<()> {
        let attributes = self.older.attributes.ok_or(Error::invalid(NO_ID))?;
        let words = self.words().ok_or(Error::invalid(NO_ID))?;
        let count = u32::try_from(modifiers.len()).map_err(|_| Error::invalid(NO_ID))?;
        var_int(count)?.encode(&mut w)?;
        for modifier in modifiers {
            let attribute = attributes.id_of(ResourceLocation::split_unchecked(modifier.attribute));
            var_int(attribute.ok_or(Error::invalid(NO_ID))?)?.encode(&mut w)?;
            modifier.id.encode(&mut w)?;
            modifier.amount.encode(&mut w)?;
            self.word(words.operation, modifier.operation)?
                .encode(&mut w)?;
            self.word(words.slot, modifier.slot)?.encode(&mut w)?;
        }
        Ok(())
    }

    fn word(&self, node: NodeId, name: &str) -> Result<VarInt> {
        let Some(Shape::Word(words)) = self.older.stacks.node(node) else {
            return Err(Error::invalid(NO_ID));
        };
        words
            .iter()
            .find(|word| word.name == name)
            .map(|word| VarInt(word.id))
            .ok_or(Error::invalid(NO_ID))
    }

    fn words(&self) -> Option<ModifierWords> {
        let shapes = &self.older.stacks;
        let component = u16::try_from(self.component).ok()?;
        let Shape::Record { fields, .. } =
            shapes.node(shapes.component_root(ComponentType(component))?)?
        else {
            return None;
        };
        let Shape::List { item, .. } = shapes.node(fields.first()?.shape)? else {
            return None;
        };
        let Shape::Record { fields, .. } = shapes.node(*item)? else {
            return None;
        };
        let field = |name| {
            fields
                .iter()
                .find(|field| field.name == name)
                .map(|field| field.shape)
        };
        Some(ModifierWords {
            operation: field("operation")?,
            slot: field("slot")?,
        })
    }
}

struct ModifierWords {
    operation: NodeId,
    slot: NodeId,
}

impl Encode for HiddenEntry {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        var_int(self.component)?.encode(&mut w)?;
        match self.default {
            HiddenValue::Modifiers(modifiers) => self.modifiers(modifiers, &mut w)?,
            HiddenValue::Song(song) => (false, song).encode(&mut w)?,
        }
        false.encode(w)
    }
}
