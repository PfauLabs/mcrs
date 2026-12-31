use mcrs_minecraft_item_shape::Fate;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::Budget;
use mcrs_minecraft_protocol_translation_rules::ComponentAt;
use mcrs_minecraft_protocol_translation_rules::ComponentRule;
use mcrs_minecraft_protocol_translation_rules::HopSink;
use mcrs_minecraft_protocol_translation_rules::hop_patch;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_protocol_translation_core::Direction;

use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_rules::AdvancementPosition;
use mcrs_minecraft_protocol_translation_rules::MissingComponent;
use mcrs_minecraft_protocol_translation_rules::RecipeRules;
use mcrs_minecraft_protocol_translation_rules::RemovalCut;
use mcrs_minecraft_protocol_translation_rules::StackForm;
use mcrs_minecraft_protocol_translation_rules::StackRules;
use mcrs_minecraft_protocol_translation_rules::StackSplice;
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::TagForm;
use mcrs_minecraft_protocol_translation_rules::mapped_component;
use mcrs_minecraft_protocol_translation_rules::no_prelude;
use mcrs_minecraft_protocol_translation_rules::slot_display;

use crate::body::NBT_RULES;

const TOOLTIP_DISPLAY: ComponentType =
    ComponentType(DataComponentType::TooltipDisplay.id().number());
const CONSUMABLE: ComponentType = ComponentType(DataComponentType::Consumable.id().number());
const EQUIPPABLE: ComponentType = ComponentType(DataComponentType::Equippable.id().number());

pub(crate) static RULES: StackRules = StackRules {
    nbt: &NBT_RULES,
    patch,
    prelude: no_prelude,
    slot_display,
    component: mapped_component,
    missing: MissingComponent::Drop,
    droppable: &[],
    removal_cut: RemovalCut::Counted,
    tags: TagForm::KeptHolderSet,
    displayed: StackForm::Template,
    advancement: AdvancementPosition::KeptAfterRequirements,
    recipes: RecipeRules::NATIVE,
};

pub(crate) fn down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    RULES.down(stacks, editor)
}

fn patch<'a>(
    core: &mut StackSplice<'_, 'a, '_>,
    input: &mut &'a [u8],
    level: u32,
) -> Result<(), ShapeError> {
    hop_patch(core, input, level, Cases)
}

struct Cases;

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    hop: Direction,
    empty_sound: Option<u32>,
    cases: Cases,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn sink(&mut self) -> HopSink<'_, 'c, 'a, 'e, Cases> {
        HopSink::new(self.core, &mut self.cases)
    }

    fn new(core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        let hop = core.direction();
        let sounds = &core.remaps().sound_event;
        let older = match hop {
            Direction::Down => sounds.to(),
            Direction::Up => sounds.from(),
        };
        Self {
            empty_sound: older.empty_sound(),
            core,
            hop,
            cases: Cases,
        }
    }

    fn insert(&mut self, at: &'a [u8], value: &impl Encode) -> Result<(), ShapeError> {
        let field = self.core.field(at, at)?;
        self.core.insert(&field, value)
    }

    fn native(&self, component: ComponentType) -> Option<ComponentType> {
        match self.hop {
            Direction::Down => Some(component),
            Direction::Up => self
                .core
                .remaps()
                .data_component_type
                .get(u32::from(component.0))
                .and_then(|target| u16::try_from(target).ok())
                .map(ComponentType),
        }
    }

    fn tooltip(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let at = *input;
        match self.hop {
            Direction::Down => {
                let Some((split_lines, rest)) = fields.split_first() else {
                    return Err(self.core.fail(TranslateError::Internal));
                };
                walk.fields(
                    core::slice::from_ref(split_lines),
                    input,
                    level,
                    &mut CheckOnly(&mut Budget::unlimited()),
                )?;
                if at.first() == Some(&0) {
                    self.core.count(1);
                }
                self.core.remove(at, input)?;
                walk.fields(rest, input, level, &mut self.sink())
            }
            Direction::Up => {
                self.insert(at, &1u8)?;
                walk.fields(fields, input, level, &mut self.sink())
            }
        }
    }

    fn sounds(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let inner = match self.hop {
            Direction::Down => level.saturating_add(1),
            Direction::Up => level,
        };
        for field in *fields {
            match self.sound_field(walk, field) {
                Some(sound) => self.sound(walk, sound, input, inner)?,
                None => {
                    walk.fields(core::slice::from_ref(field), input, level, &mut self.sink())?;
                }
            }
        }
        Ok(())
    }

    fn sound_field(&self, walk: WireCheck<'_>, field: &Field) -> Option<NodeId> {
        let node = match self.hop {
            Direction::Down => match walk.node(field.shape) {
                Some(Shape::Optional(item)) => *item,
                _ => return None,
            },
            Direction::Up => field.shape,
        };
        match walk.node(node) {
            Some(Shape::EntryOrInline {
                registry: NameTable::SoundEvent,
                ..
            }) => Some(node),
            _ => None,
        }
    }

    fn sound(
        &mut self,
        walk: WireCheck<'_>,
        sound: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(holder) = self.empty_sound.and_then(|empty| empty.checked_add(1)) else {
            return Err(self.core.fail(TranslateError::Unsupported));
        };
        let at = *input;
        match self.hop {
            Direction::Down => {
                let (present, rest) = at.split_first().ok_or(ShapeError::UnexpectedEnd)?;
                *input = rest;
                if *present == 0 {
                    let holder = self.core.var_int(holder)?;
                    return self.core.replace(at, rest, &holder).map(drop);
                }
                self.core.remove(at, rest)?;
            }
            Direction::Up => {
                let mut rest = at;
                let raw = VarInt::decode(&mut rest).map_err(|_| ShapeError::Malformed)?;
                if u32::try_from(raw.0).ok() == Some(holder) {
                    *input = rest;
                    return self.core.replace(at, rest, &0u8).map(drop);
                }
                self.insert(at, &1u8)?;
            }
        }
        walk.nested(sound, input, level, &mut self.sink())
    }
}

impl<'a> ComponentRule<'a> for Cases {
    fn component(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        at: ComponentAt<'_, '_, 'a>,
    ) -> Result<Option<Fate>, ShapeError> {
        let ComponentAt {
            walk,
            component,
            root,
            input,
            level,
        } = at;
        let mut splice = Splice::new(core);
        match splice.native(component) {
            Some(TOOLTIP_DISPLAY) => splice.tooltip(walk, root, input, level)?,
            Some(CONSUMABLE | EQUIPPABLE) => splice.sounds(walk, root, input, level)?,
            _ => return Ok(None),
        }
        Ok(Some(Fate::Kept))
    }
}
