use mcrs_minecraft_protocol::Result;
use mcrs_minecraft_recipe::Ingredient;
use mcrs_minecraft_recipe_key::recipe_book_category_keys::RecipeBookCategory;
use mcrs_minecraft_recipe_key::recipe_display_keys::RecipeDisplayType;
use mcrs_minecraft_recipe_key::slot_display_keys::SlotDisplayType;
use std::io::Write;

use mcrs_minecraft_codec::Validate;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_registries::{FromWire, Refs, Resolved, Wire};
use mcrs_minecraft_trim::TrimPatternRef;
use mcrs_minecraft_wire::{Decode, Encode};

use mcrs_minecraft_item::ItemValue;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::wire::{ErrorKind, MAX_NESTING};
use mcrs_minecraft_protocol_field::entity::OptionalUnsignedInt;

const MAX_PREALLOCATED_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, FromWire)]
pub enum SlotDisplay<M: Refs = Resolved> {
    Empty,
    AnyFuel,
    WithAnyPotion {
        contents: Box<SlotDisplay<M>>,
    },
    OnlyWithComponent {
        contents: Box<SlotDisplay<M>>,
        component: DataComponentType,
    },
    Item {
        item: M::Id<Item>,
    },
    ItemStack {
        item: ItemValue<M>,
    },
    Tag {
        tag: M::Set<Item>,
    },
    Dyed {
        dye: Box<SlotDisplay<M>>,
        target: Box<SlotDisplay<M>>,
    },
    SmithingTrim {
        base: Box<SlotDisplay<M>>,
        material: Box<SlotDisplay<M>>,
        pattern: TrimPatternRef<M>,
    },
    WithRemainder {
        input: Box<SlotDisplay<M>>,
        remainder: Box<SlotDisplay<M>>,
    },
    Composite {
        contents: Vec<SlotDisplay<M>>,
    },
}

impl<M: Refs> SlotDisplay<M> {
    pub fn kind(&self) -> SlotDisplayType {
        match self {
            Self::Empty => SlotDisplayType::Empty,
            Self::AnyFuel => SlotDisplayType::AnyFuel,
            Self::WithAnyPotion { .. } => SlotDisplayType::WithAnyPotion,
            Self::OnlyWithComponent { .. } => SlotDisplayType::OnlyWithComponent,
            Self::Item { .. } => SlotDisplayType::Item,
            Self::ItemStack { .. } => SlotDisplayType::ItemStack,
            Self::Tag { .. } => SlotDisplayType::Tag,
            Self::Dyed { .. } => SlotDisplayType::Dyed,
            Self::SmithingTrim { .. } => SlotDisplayType::SmithingTrim,
            Self::WithRemainder { .. } => SlotDisplayType::WithRemainder,
            Self::Composite { .. } => SlotDisplayType::Composite,
        }
    }
}

impl mcrs_minecraft_protocol::Encode for SlotDisplay<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        let w: &mut dyn Write = &mut w;
        self.kind().encode(&mut *w)?;
        match self {
            Self::Empty | Self::AnyFuel => Ok(()),
            Self::WithAnyPotion { contents } => contents.encode(w),
            Self::OnlyWithComponent {
                contents,
                component,
            } => {
                contents.encode(&mut *w)?;
                component.encode(w)
            }
            Self::Item { item } => item.encode(w),
            Self::ItemStack { item } => item.encode(w),
            Self::Tag { tag } => tag.encode(w),
            Self::Dyed { dye, target } => {
                dye.encode(&mut *w)?;
                target.encode(w)
            }
            Self::SmithingTrim {
                base,
                material,
                pattern,
            } => {
                base.encode(&mut *w)?;
                material.encode(&mut *w)?;
                pattern.encode(w)
            }
            Self::WithRemainder { input, remainder } => {
                input.encode(&mut *w)?;
                remainder.encode(w)
            }
            Self::Composite { contents } => contents.encode(w),
        }
    }
}

impl mcrs_minecraft_protocol::Decode<'_> for SlotDisplay<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        decode_slot_display(r, MAX_NESTING)
    }
}

fn decode_slot_display(r: &mut &[u8], depth: u32) -> Result<SlotDisplay<Wire>> {
    let Some(depth) = depth.checked_sub(1) else {
        return Err(ErrorKind::TooDeep { max: MAX_NESTING }.into());
    };
    let boxed = |r: &mut &[u8]| decode_slot_display(r, depth).map(Box::new);
    Ok(match SlotDisplayType::decode(r)? {
        SlotDisplayType::Empty => SlotDisplay::Empty,
        SlotDisplayType::AnyFuel => SlotDisplay::AnyFuel,
        SlotDisplayType::WithAnyPotion => SlotDisplay::WithAnyPotion {
            contents: boxed(r)?,
        },
        SlotDisplayType::OnlyWithComponent => SlotDisplay::OnlyWithComponent {
            contents: boxed(r)?,
            component: DataComponentType::decode(r)?,
        },
        SlotDisplayType::Item => SlotDisplay::Item {
            item: mcrs_minecraft_protocol::Decode::decode(r)?,
        },
        SlotDisplayType::ItemStack => SlotDisplay::ItemStack {
            item: ItemValue::decode(r)?,
        },
        SlotDisplayType::Tag => SlotDisplay::Tag {
            tag: mcrs_minecraft_protocol::Decode::decode(r)?,
        },
        SlotDisplayType::Dyed => SlotDisplay::Dyed {
            dye: boxed(r)?,
            target: boxed(r)?,
        },
        SlotDisplayType::SmithingTrim => SlotDisplay::SmithingTrim {
            base: boxed(r)?,
            material: boxed(r)?,
            pattern: mcrs_minecraft_protocol::Decode::decode(r)?,
        },
        SlotDisplayType::WithRemainder => SlotDisplay::WithRemainder {
            input: boxed(r)?,
            remainder: boxed(r)?,
        },
        SlotDisplayType::Composite => SlotDisplay::Composite {
            contents: decode_slot_displays(r, depth)?,
        },
    })
}

fn decode_slot_displays(r: &mut &[u8], depth: u32) -> Result<Vec<SlotDisplay<Wire>>> {
    let VarInt(count) = VarInt::decode(r)?;
    let count = usize::try_from(count).map_err(|_| ErrorKind::NegativeLength(count))?;
    if count > r.len() {
        return Err(ErrorKind::UnexpectedEnd.into());
    }
    let mut displays =
        Vec::with_capacity(count.min(MAX_PREALLOCATED_BYTES / size_of::<SlotDisplay<Wire>>()));
    for _ in 0..count {
        displays.push(decode_slot_display(r, depth)?);
    }
    Ok(displays)
}

#[derive(Clone, Debug, PartialEq, FromWire)]
pub enum RecipeDisplay<M: Refs = Resolved> {
    CraftingShapeless {
        ingredients: Vec<SlotDisplay<M>>,
        result: SlotDisplay<M>,
        crafting_station: SlotDisplay<M>,
    },
    CraftingShaped {
        width: i32,
        height: i32,
        ingredients: Vec<SlotDisplay<M>>,
        result: SlotDisplay<M>,
        crafting_station: SlotDisplay<M>,
    },
    Furnace {
        ingredient: SlotDisplay<M>,
        fuel: SlotDisplay<M>,
        result: SlotDisplay<M>,
        crafting_station: SlotDisplay<M>,
        duration: i32,
        experience: f32,
    },
    Stonecutter {
        input: SlotDisplay<M>,
        result: SlotDisplay<M>,
        crafting_station: SlotDisplay<M>,
    },
    Smithing {
        template: SlotDisplay<M>,
        base: SlotDisplay<M>,
        addition: SlotDisplay<M>,
        result: SlotDisplay<M>,
        crafting_station: SlotDisplay<M>,
    },
}

impl<M: Refs> RecipeDisplay<M> {
    pub fn kind(&self) -> RecipeDisplayType {
        match self {
            Self::CraftingShapeless { .. } => RecipeDisplayType::CraftingShapeless,
            Self::CraftingShaped { .. } => RecipeDisplayType::CraftingShaped,
            Self::Furnace { .. } => RecipeDisplayType::Furnace,
            Self::Stonecutter { .. } => RecipeDisplayType::Stonecutter,
            Self::Smithing { .. } => RecipeDisplayType::Smithing,
        }
    }
}

impl<M: Refs> Validate for RecipeDisplay<M> {
    fn validate(&self) -> Result<(), String> {
        if let Self::CraftingShaped {
            width,
            height,
            ingredients,
            ..
        } = self
            && ingredients.len() as i64 != i64::from(*width) * i64::from(*height)
        {
            return Err("Invalid shaped recipe display contents".into());
        }
        Ok(())
    }
}

impl mcrs_minecraft_protocol::Encode for RecipeDisplay<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.validate()
            .map_err(mcrs_minecraft_protocol::Error::invalid)?;
        self.kind().encode(&mut w)?;
        match self {
            Self::CraftingShapeless {
                ingredients,
                result,
                crafting_station,
            } => {
                ingredients.encode(&mut w)?;
                result.encode(&mut w)?;
                crafting_station.encode(w)
            }
            Self::CraftingShaped {
                width,
                height,
                ingredients,
                result,
                crafting_station,
            } => {
                VarInt(*width).encode(&mut w)?;
                VarInt(*height).encode(&mut w)?;
                ingredients.encode(&mut w)?;
                result.encode(&mut w)?;
                crafting_station.encode(w)
            }
            Self::Furnace {
                ingredient,
                fuel,
                result,
                crafting_station,
                duration,
                experience,
            } => {
                ingredient.encode(&mut w)?;
                fuel.encode(&mut w)?;
                result.encode(&mut w)?;
                crafting_station.encode(&mut w)?;
                VarInt(*duration).encode(&mut w)?;
                experience.encode(w)
            }
            Self::Stonecutter {
                input,
                result,
                crafting_station,
            } => {
                input.encode(&mut w)?;
                result.encode(&mut w)?;
                crafting_station.encode(w)
            }
            Self::Smithing {
                template,
                base,
                addition,
                result,
                crafting_station,
            } => {
                template.encode(&mut w)?;
                base.encode(&mut w)?;
                addition.encode(&mut w)?;
                result.encode(&mut w)?;
                crafting_station.encode(w)
            }
        }
    }
}

impl mcrs_minecraft_protocol::Decode<'_> for RecipeDisplay<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let slot = |r: &mut &[u8]| SlotDisplay::decode(r);
        let display = match RecipeDisplayType::decode(r)? {
            RecipeDisplayType::CraftingShapeless => Self::CraftingShapeless {
                ingredients: Vec::decode(r)?,
                result: slot(r)?,
                crafting_station: slot(r)?,
            },
            RecipeDisplayType::CraftingShaped => Self::CraftingShaped {
                width: VarInt::decode(r)?.0,
                height: VarInt::decode(r)?.0,
                ingredients: Vec::decode(r)?,
                result: slot(r)?,
                crafting_station: slot(r)?,
            },
            RecipeDisplayType::Furnace => Self::Furnace {
                ingredient: slot(r)?,
                fuel: slot(r)?,
                result: slot(r)?,
                crafting_station: slot(r)?,
                duration: VarInt::decode(r)?.0,
                experience: f32::decode(r)?,
            },
            RecipeDisplayType::Stonecutter => Self::Stonecutter {
                input: slot(r)?,
                result: slot(r)?,
                crafting_station: slot(r)?,
            },
            RecipeDisplayType::Smithing => Self::Smithing {
                template: slot(r)?,
                base: slot(r)?,
                addition: slot(r)?,
                result: slot(r)?,
                crafting_station: slot(r)?,
            },
        };
        display
            .validate()
            .map_err(mcrs_minecraft_protocol::Error::invalid)?;
        Ok(display)
    }
}

#[derive(Clone, Debug, PartialEq, FromWire)]
pub struct RecipeBookEntry<M: Refs = Resolved> {
    pub id: VarInt,
    pub display: RecipeDisplay<M>,
    pub group: Option<u32>,
    pub category: RecipeBookCategory,
    pub crafting_requirements: Option<Vec<Ingredient<M>>>,
    pub flags: u8,
}

impl RecipeBookEntry {
    pub const FLAG_NOTIFICATION: u8 = 1;
    pub const FLAG_HIGHLIGHT: u8 = 2;
}

impl mcrs_minecraft_protocol::Encode for RecipeBookEntry<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.id.encode(&mut w)?;
        self.display.encode(&mut w)?;
        OptionalUnsignedInt(self.group).encode(&mut w)?;
        self.category.encode(&mut w)?;
        self.crafting_requirements.encode(&mut w)?;
        self.flags.encode(w)
    }
}

impl mcrs_minecraft_protocol::Decode<'_> for RecipeBookEntry<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(RecipeBookEntry {
            id: VarInt::decode(r)?,
            display: RecipeDisplay::decode(r)?,
            group: OptionalUnsignedInt::decode(r)?.0,
            category: RecipeBookCategory::decode(r)?,
            crafting_requirements: Option::decode(r)?,
            flags: u8::decode(r)?,
        })
    }
}

pub type RecipePropertySet<M = Resolved> = Vec<<M as Refs>::Id<Item>>;

#[derive(Clone, Debug, PartialEq, FromWire, Encode, Decode)]
pub struct SelectableRecipe<M: Refs = Resolved> {
    pub input: Ingredient<M>,
    pub option_display: SlotDisplay<M>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Encode, Decode)]
pub struct RecipeBookTypeSettings {
    pub open: bool,
    pub filtering: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Encode, Decode)]
pub struct RecipeBookSettings {
    pub crafting: RecipeBookTypeSettings,
    pub furnace: RecipeBookTypeSettings,
    pub blast_furnace: RecipeBookTypeSettings,
    pub smoker: RecipeBookTypeSettings,
}
