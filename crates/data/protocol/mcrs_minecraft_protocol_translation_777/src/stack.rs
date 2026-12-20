use alloc::vec::Vec;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::SHAPES_777;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::registry_ids::v778 as registry;

use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::HopContext;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Records;
use mcrs_minecraft_protocol_translation_core::SessionState;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_stack::AdvancementPosition;
use mcrs_minecraft_protocol_translation_stack::StackForm;
use mcrs_minecraft_protocol_translation_stack::StackRules;
use mcrs_minecraft_protocol_translation_stack::StackSplice;
use mcrs_minecraft_protocol_translation_stack::Stacks;
use mcrs_minecraft_protocol_translation_stack::TagForm;
use mcrs_minecraft_protocol_translation_stack::slot_display;
use mcrs_minecraft_protocol_translation_stack::splice_required;
use mcrs_minecraft_protocol_translation_stack::splice_stack;
use mcrs_minecraft_protocol_translation_stack::{item_packet, item_route};

use crate::configuration::HOVERS;

const STACK_COMPONENTS_LEVEL: u32 = 2;
const TOOLTIP_DISPLAY: ComponentType =
    ComponentType(registry::data_component_type::TOOLTIP_DISPLAY);
const CONSUMABLE: ComponentType = ComponentType(registry::data_component_type::CONSUMABLE);
const EQUIPPABLE: ComponentType = ComponentType(registry::data_component_type::EQUIPPABLE);

static RULES_777: StackRules = StackRules {
    stack: down,
    template: template_down,
    required,
    slot_display,
    component: |remaps, source| remaps.data_component_type.get(source),
    tags: TagForm::KeptHolderSet,
    advancement: AdvancementPosition::KeptAfterRequirements,
    text: |e, field| HOVERS.text(e, field),
};

pub(crate) fn item_packets(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let Some(route) = item_route(&hop.plans, id)? else {
        return Ok(false);
    };
    let mut stacks = Stacks::new(&hop.down, &[], &mut session.counters.degraded);
    let (edits, scratch) = (&mut session.edits, &mut session.scratch);
    item_packet(&RULES_777, route, &mut stacks, edits, scratch, body, out).map(|()| true)
}

pub(crate) fn down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut probe = editor.rest();
    scan_wire(&SHAPES, &mut probe, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    walk(Direction::Down, StackForm::Stack, stacks, editor)
}

fn template_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    walk(Direction::Down, StackForm::Template, stacks, editor)
}

pub(crate) fn up(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let stack = editor.span(|editor| walk(Direction::Up, StackForm::Stack, stacks, editor))?;
    editor.check(&stack, whole_stack)
}

fn required(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
    scratch: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    splice_required(stacks, &[], &SHAPES, editor, scratch, |core, input| {
        SHAPES.patch(
            input,
            STACK_COMPONENTS_LEVEL,
            &mut Splice::new(Direction::Down, core),
        )
    })
}

fn walk(
    hop: Direction,
    form: StackForm,
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut rest = editor.rest();
    let mut core = StackSplice::new(stacks, &[], editor, rest);
    splice_stack(&mut core, form, &mut rest, |core, input| {
        shapes(hop).patch(input, STACK_COMPONENTS_LEVEL, &mut Splice::new(hop, core))
    })?;
    editor.read_to(rest).map(drop)
}

fn whole_stack(bytes: &[u8]) -> Result<(), TranslateError> {
    let mut rest = bytes;
    scan_wire(&SHAPES, &mut rest, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    if rest.is_empty() {
        Ok(())
    } else {
        Err(TranslateError::Malformed(Malformed::Stack))
    }
}

const fn shapes(hop: Direction) -> &'static ShapeTable<'static> {
    match hop {
        Direction::Down => &SHAPES,
        Direction::Up => &SHAPES_777,
    }
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    hop: Direction,
    empty_sound: Option<u32>,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(hop: Direction, core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        let sounds = &core.remaps().sound_event;
        let older = match hop {
            Direction::Down => sounds.to(),
            Direction::Up => sounds.from(),
        };
        Self {
            empty_sound: older.empty_sound(),
            core,
            hop,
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
                    &mut CheckOnly,
                )?;
                if at.first() == Some(&0) {
                    self.core.count(1);
                }
                self.core.remove(at, input)?;
                walk.fields(rest, input, level, self)
            }
            Direction::Up => {
                self.insert(at, &1u8)?;
                walk.fields(fields, input, level, self)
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
                None => walk.fields(core::slice::from_ref(field), input, level, self)?,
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
        walk.value(sound, input, level, self)
    }
}

impl<'a> WireSink<'a> for Splice<'_, '_, 'a, '_> {
    type Mark = Part<'a, ()>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        self.core.entry(table, id, form, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        let Ok(source) = u32::try_from(raw) else {
            return Ok(Patch::Keep(raw));
        };
        let components = &self.core.remaps().data_component_type;
        let Some(target) = components.get(source) else {
            return match self.hop {
                Direction::Down => Ok(Patch::Drop(raw)),
                Direction::Up => Err(self.core.fail(TranslateError::MissingMapping {
                    domain: components.domain(),
                    id: source,
                })),
            };
        };
        self.core.retarget(source, target, token)?;
        Ok(Patch::Keep(raw))
    }

    fn takes(&self, component: ComponentType) -> bool {
        matches!(
            self.native(component),
            Some(TOOLTIP_DISPLAY | CONSUMABLE | EQUIPPABLE)
        )
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        match self.native(component) {
            Some(TOOLTIP_DISPLAY) => self.tooltip(walk, root, input, level),
            Some(CONSUMABLE | EQUIPPABLE) => self.sounds(walk, root, input, level),
            _ => walk.value(root, input, level, self),
        }
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Part<'a, ()>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, mark: Part<'a, ()>, count: u32) -> Result<(), ShapeError> {
        self.core.recount(mark, count)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], _kind: Cut) -> Result<(), ShapeError> {
        self.core.count(1);
        self.core.remove(from, to)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        match self.hop {
            Direction::Down => self.core.text(token, |e, field| HOVERS.text(e, field)),
            Direction::Up => Ok(()),
        }
    }
}
