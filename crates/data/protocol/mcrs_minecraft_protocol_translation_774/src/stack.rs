use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::EmptyStack;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::PatchEntry;
use mcrs_minecraft_item_shape::SavedNbt;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::BudgetKind;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_rules::same_key;
use mcrs_minecraft_protocol_translation_rules::trim_pattern_holder;
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, Component, Count, MissingComponent, RecipeRules, RemovalCut, StackForm,
    StackRules, StackSplice, Stacks, TagForm, mapped_component,
};
use mcrs_minecraft_protocol_translation_rules::{source_slot_display, target_slot_display};
use mcrs_minecraft_recipe_key::slot_display_keys::SlotDisplayType;

use crate::body;

const PRESENT: u8 = 1;
const TAG_SET: VarInt = VarInt(0);
const BYPASSED_BY: &str = "bypassed_by";
const JUKEBOX_SONG: &str = "minecraft:jukebox_song";
const INSTRUMENT: &str = "minecraft:instrument";
const TRIM_MATERIAL: &str = "minecraft:trim_material";
const DAMAGE_TYPE: &str = "minecraft:damage_type";
const CHICKEN_VARIANT: &str = "minecraft:chicken_variant";
const ZOMBIE_NAUTILUS_VARIANT: &str = "minecraft:zombie_nautilus_variant";

const ONE: VarInt = VarInt(1);
const NONE: VarInt = VarInt(0);
const ABSENT: [u8; 3] = [0; 3];

pub(crate) static RULES: StackRules = StackRules {
    patch,
    prelude,
    slot_display,
    component: mapped_component,
    missing: MissingComponent::DropMarked,
    droppable: &[],
    removal_cut: RemovalCut::ByHistory,
    tags: TagForm::Name,
    displayed: StackForm::Template,
    advancement: AdvancementPosition::InDisplay,
    recipes: RecipeRules::NATIVE,
    text: |e, field| body::HOVERS.text(e, field),
};

pub fn down(stacks: &mut Stacks<'_>, editor: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    RULES.down(stacks, editor)
}

pub fn template_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    RULES.template_down(stacks, editor)
}

fn max_count() -> i32 {
    i32::from(mcrs_minecraft_item_stack::Count::MAX)
}

fn prelude(
    hop: Direction,
    form: StackForm,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    match (hop, form) {
        (Direction::Down, StackForm::Stack) => {
            let mut count = editor.rest();
            let count = VarInt::decode(&mut count).map_err(|_| MALFORMED)?.0;
            if count > max_count() {
                return Err(TranslateError::Unsupported);
            }
            Ok(())
        }
        (Direction::Down, StackForm::Template) => {
            let start = editor.rest();
            let mut input = start;
            VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
            let count_at = input;
            let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            if !(1..=max_count()).contains(&count) {
                return Err(TranslateError::Unsupported);
            }
            let item = editor.between(start, start)?;
            editor.insert(&item, &VarInt(count))?;
            let field = editor.between(count_at, input)?;
            editor.remove(&field)
        }
        (Direction::Up, _) => {
            let mut count = editor.rest();
            let count = VarInt::decode(&mut count)
                .map_err(|_| TranslateError::Malformed(Malformed::Stack))?
                .0;
            if !(0..=max_count()).contains(&count) {
                return Err(TranslateError::Malformed(Malformed::Stack));
            }
            Ok(())
        }
    }
}

fn patch<'a>(
    core: &mut StackSplice<'_, 'a, '_>,
    input: &mut &'a [u8],
    level: u32,
) -> Result<(), ShapeError> {
    let shapes = &core.remaps().from.stacks;
    shapes.patch(input, level, &mut Splice::new(core))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    Holder,
    Reference(&'static str),
    EntrySet,
    BlocksAttacks,
}

#[derive(Clone, Copy)]
struct Pending<'a> {
    source: u32,
    target: u32,
    token: Token<'a>,
}

fn stack_var_int(input: &mut &[u8]) -> Result<i32, ShapeError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| ShapeError::Malformed)
}

fn holder_count(input: &mut &[u8]) -> Result<u32, ShapeError> {
    u32::try_from(stack_var_int(input)?).map_err(|_| ShapeError::Malformed)
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    pending: Option<Pending<'a>>,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        Self {
            core,
            pending: None,
        }
    }

    fn hop(&self) -> Direction {
        self.core.direction()
    }

    fn special(&self, component: ComponentType) -> Option<Special> {
        match self.core.component_key(component)? {
            DataComponentType::UseRemainder
            | DataComponentType::ChargedProjectiles
            | DataComponentType::BundleContents
            | DataComponentType::Container => Some(Special::Holder),
            DataComponentType::JukeboxPlayable => Some(Special::Reference(JUKEBOX_SONG)),
            DataComponentType::Instrument => Some(Special::Reference(INSTRUMENT)),
            DataComponentType::ProvidesTrimMaterial => Some(Special::Reference(TRIM_MATERIAL)),
            DataComponentType::DamageType => Some(Special::Reference(DAMAGE_TYPE)),
            DataComponentType::ChickenVariant => Some(Special::Reference(CHICKEN_VARIANT)),
            DataComponentType::ZombieNautilusVariant => {
                Some(Special::Reference(ZOMBIE_NAUTILUS_VARIANT))
            }
            DataComponentType::DamageResistant | DataComponentType::ProvidesBannerPatterns => {
                Some(Special::EntrySet)
            }
            DataComponentType::BlocksAttacks => Some(Special::BlocksAttacks),
            _ => None,
        }
    }

    fn retarget_pending(&mut self) -> Result<(), ShapeError> {
        match self.pending.take() {
            Some(pending) => self
                .core
                .retarget(pending.source, pending.target, pending.token),
            None => Ok(()),
        }
    }

    fn remove_component(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(pending) = self.pending.take() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        walk.value(root, input, level, &mut CheckOnly)?;
        self.core.discard(pending.token.at, input)
    }

    fn fields(
        &self,
        walk: WireCheck<'_>,
        root: NodeId,
    ) -> Result<(&'static [Field], usize), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(ShapeError::Malformed);
        };
        let at = fields
            .iter()
            .position(|field| field.name == BYPASSED_BY)
            .ok_or(ShapeError::Malformed)?;
        Ok((fields, at))
    }

    fn entry_set(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let start = *input;
        let mut peek = start;
        let listed = stack_var_int(&mut peek)?;
        if self.hop() == Direction::Down && listed != 0 {
            return self.remove_component(walk, root, input, level);
        }
        self.retarget_pending()?;
        walk.value(root, input, level, &mut CheckOnly)?;
        match self.hop() {
            Direction::Down => self.core.remove(start, peek),
            Direction::Up => {
                let at = self.core.field(start, start)?;
                self.core.insert(&at, &TAG_SET)
            }
        }
    }

    fn blocks_attacks(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let (fields, at) = self.fields(walk, root)?;
        let head = fields.get(..at).ok_or(ShapeError::Malformed)?;
        let tail = fields
            .get(at.saturating_add(1)..)
            .ok_or(ShapeError::Malformed)?;
        if self.hop() == Direction::Down {
            let mut peek = *input;
            walk.fields(head, &mut peek, level, &mut CheckOnly)?;
            let (present, mut rest) = peek.split_first().ok_or(ShapeError::UnexpectedEnd)?;
            if *present != 0 && stack_var_int(&mut rest)? != 0 {
                return self.remove_component(walk, root, input, level);
            }
        }
        self.retarget_pending()?;
        walk.fields(head, input, level, self)?;
        let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        if *present != 0 {
            let start = *input;
            if self.hop() == Direction::Down {
                stack_var_int(input)?;
                self.core.remove(start, input)?;
            } else {
                let at = self.core.field(start, start)?;
                self.core.insert(&at, &TAG_SET)?;
            }
            <&[u8]>::decode(input).map_err(|_| ShapeError::Malformed)?;
        }
        walk.fields(tail, input, level, self)
    }

    fn reference(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
        registry: &str,
    ) -> Result<(), ShapeError> {
        self.retarget_pending()?;
        let start = *input;
        if self.hop() == Direction::Down {
            let at = self.core.field(start, start)?;
            self.core.insert(&at, &PRESENT)?;
            return walk.value(root, input, level, self);
        }
        let Some(Shape::Choice { cases, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some(&[_, entry]) = cases
            .get(..2)
            .and_then(|cases| <&[NodeId; 2]>::try_from(cases).ok())
        else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        if *present != 0 {
            self.core.remove(start, rest)?;
            return walk.value(entry, input, level, self);
        }
        let first = match walk.node(entry) {
            Some(Shape::Entry(_)) => 0,
            Some(Shape::EntryOrInline { .. }) => 1,
            _ => return Err(self.core.fail(TranslateError::Internal)),
        };
        let name = <&[u8]>::decode(input).map_err(|_| ShapeError::Malformed)?;
        let name = core::str::from_utf8(name).map_err(|_| ShapeError::Malformed)?;
        let id = self
            .core
            .registry_keys()
            .iter()
            .find(|keys| keys.registry == registry)
            .and_then(|keys| keys.keys.iter().position(|key| same_key(key, name)))
            .and_then(|at| at.checked_add(first))
            .and_then(|at| i32::try_from(at).ok());
        let Some(id) = id else {
            return Err(self.core.fail(TranslateError::Malformed(Malformed::Stack)));
        };
        self.core.replace(start, input, &VarInt(id)).map(drop)
    }

    fn holder(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        self.retarget_pending()?;
        let mut checked = *input;
        walk.value(root, &mut checked, level, &mut CheckOnly)?;
        match (self.hop(), walk.node(root)) {
            (Direction::Down, Some(Shape::Stack)) => self.template_to_stack(input, level),
            (Direction::Down, Some(Shape::List { single, .. })) => {
                let count = holder_count(input)?;
                let stack = single.nested_level(count, level);
                (0..count).try_for_each(|_| self.template_to_stack(input, stack))
            }
            (Direction::Down, Some(Shape::Slots { .. })) => {
                let count = holder_count(input)?;
                let stack = level.saturating_add(2);
                for _ in 0..count {
                    let at = *input;
                    let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
                    *input = rest;
                    if *present != 0 {
                        self.core.remove(at, rest)?;
                        self.template_to_stack(input, stack)?;
                    }
                }
                Ok(())
            }
            (Direction::Up, Some(Shape::WireStack(empty))) => {
                self.stack_to_template(input, level, *empty)
            }
            (Direction::Up, Some(Shape::List { item, single, .. })) => {
                let Some(Shape::WireStack(empty)) = walk.node(*item) else {
                    return Err(self.core.fail(TranslateError::Internal));
                };
                let empty = *empty;
                let count = holder_count(input)?;
                let stack = single.nested_level(count, level);
                (0..count).try_for_each(|_| self.stack_to_template(input, stack, empty))
            }
            _ => Err(self.core.fail(TranslateError::Internal)),
        }
    }

    fn template_to_stack(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let start = *input;
        let mut peek = start;
        stack_var_int(&mut peek)?;
        let count_at = peek;
        let count = stack_var_int(&mut peek)?;
        if !(1..=max_count()).contains(&count) {
            return Err(self.core.fail(TranslateError::Unsupported));
        }
        let item = self.core.field(start, start)?;
        self.core.insert(&item, &VarInt(count))?;
        self.core.remove(count_at, peek)?;
        self.core.nested(StackForm::Template, input, level)
    }

    fn stack_to_template(
        &mut self,
        input: &mut &'a [u8],
        level: u32,
        empty: EmptyStack,
    ) -> Result<(), ShapeError> {
        let start = *input;
        let mut peek = start;
        let count = stack_var_int(&mut peek)?;
        if count == 0 && empty == EmptyStack::Allowed {
            *input = peek;
            return Ok(());
        }
        if !(1..=max_count()).contains(&count) {
            return Err(self.core.fail(TranslateError::Malformed(Malformed::Stack)));
        }
        if empty == EmptyStack::Allowed {
            let present = self.core.field(start, start)?;
            self.core.insert(&present, &PRESENT)?;
        }
        let count_end = peek;
        stack_var_int(&mut peek)?;
        let after_item = self.core.field(peek, peek)?;
        self.core.insert(&after_item, &VarInt(count))?;
        self.core.remove(start, count_end)?;
        self.core.nested(StackForm::Stack, input, level)
    }
}

impl<'a> WireSink<'a> for Splice<'_, '_, 'a, '_> {
    type Mark = Count<'a>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        self.core.entry(table, id, form, token)
    }

    fn predicate(
        &mut self,
        id: i32,
        _start: &'a [u8],
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        if self.hop() == Direction::Down
            && self.core.predicate_key(id) == Some(DataComponentPredicateType::VillagerVariant)
        {
            return Ok(Patch::Drop(id));
        }
        self.core.predicate(id, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        self.retarget_pending()?;
        let (source, target) = match self.core.component(raw, token)? {
            Component::Mapped { source, target } => (source, target),
            Component::Skip(patch) => return Ok(patch),
        };
        let deferred = u16::try_from(source).ok().is_some_and(|id| {
            matches!(
                self.special(ComponentType(id)),
                Some(Special::EntrySet | Special::BlocksAttacks)
            )
        });
        if deferred {
            self.pending = Some(Pending {
                source,
                target,
                token,
            });
        } else {
            self.core.retarget(source, target, token)?;
        }
        Ok(Patch::Keep(raw))
    }

    fn takes(&self, component: ComponentType) -> bool {
        self.special(component).is_some() || self.core.filters_debug_stick(component)
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        if self.core.filters_debug_stick(component) {
            return self
                .core
                .debug_stick(&body::HOVERS, walk, root, input, level);
        }
        match self.special(component) {
            Some(Special::Holder) => self.holder(walk, root, input, level),
            Some(Special::Reference(registry)) => {
                self.reference(walk, root, input, level, registry)
            }
            Some(Special::EntrySet) => self.entry_set(walk, root, input, level),
            Some(Special::BlocksAttacks) => self.blocks_attacks(walk, root, input, level),
            None => walk.value(root, input, level, self),
        }
    }

    fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        self.core.walked(entry)
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<SavedNbt, ShapeError> {
        self.core.saved_nbt(&body::HOVERS, node, nbt)
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Count<'a>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, count: Count<'a>, kept: u32) -> Result<(), ShapeError> {
        self.retarget_pending()?;
        self.core.recount(count, kept)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        self.core.cut(from, to, kind)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        self.core.text(&body::HOVERS, token)
    }
}

fn slot_display(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    depth: u32,
) -> Result<(), TranslateError> {
    let depth = depth
        .checked_sub(1)
        .ok_or(TranslateError::Budget(BudgetKind::Nesting))?;
    let mut peek = e.rest();
    let native = |id: i32| source_slot_display(stacks.remaps(), id);
    let kind = native(VarInt::decode(&mut peek).map_err(|_| MALFORMED)?.0).ok_or(MALFORMED)?;
    if kind == SlotDisplayType::WithAnyPotion {
        let inner = native(VarInt::decode(&mut peek).map_err(|_| MALFORMED)?.0);
        if matches!(
            inner,
            Some(SlotDisplayType::Item | SlotDisplayType::ItemStack)
        ) {
            stacks.count(1);
            return potions(rules, stacks, e);
        }
    }
    let kind_field = e.read::<VarInt>()?;
    match kind {
        SlotDisplayType::Empty | SlotDisplayType::AnyFuel => return Ok(()),
        SlotDisplayType::WithAnyPotion => {
            e.remove(&kind_field)?;
            stacks.count(1);
            return slot_display(rules, stacks, e, depth);
        }
        SlotDisplayType::OnlyWithComponent => {
            e.remove(&kind_field)?;
            stacks.count(1);
            slot_display(rules, stacks, e, depth)?;
            let component = e.read::<VarInt>()?;
            return e.remove(&component);
        }
        SlotDisplayType::Dyed => {
            e.remove(&kind_field)?;
            stacks.count(1);
            let dye = e.span(|e| slot_display(rules, stacks, e, depth))?;
            e.remove(&dye)?;
            return slot_display(rules, stacks, e, depth);
        }
        _ => {}
    }
    let written = target_slot_display(stacks.remaps(), kind)?;
    e.replace(&kind_field, &written)?;
    match kind {
        SlotDisplayType::Item => e.map_var_int(&stacks.remaps().item).map(drop),
        SlotDisplayType::ItemStack => rules.template_down(stacks, e),
        SlotDisplayType::Tag => e.read::<&[u8]>().map(drop),
        SlotDisplayType::SmithingTrim => {
            slot_display(rules, stacks, e, depth)?;
            slot_display(rules, stacks, e, depth)?;
            trim_pattern_holder(e)
        }
        SlotDisplayType::WithRemainder => {
            slot_display(rules, stacks, e, depth)?;
            slot_display(rules, stacks, e, depth)
        }
        _ => {
            let listed = e.read::<VarInt>()?.value().0;
            (0..listed).try_for_each(|_| slot_display(rules, stacks, e, depth))
        }
    }
}

fn potions(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let start = e.rest();
    let at = e.between(start, start)?;
    let display = e.span(|e| {
        e.read::<VarInt>()?;
        let inner = e.read::<VarInt>()?.value().0;
        let mut rest = e.rest();
        let item = VarInt::decode(&mut rest).map_err(|_| MALFORMED)?.0;
        if u16::try_from(inner)
            .ok()
            .and_then(SlotDisplayType::from_protocol_id)
            == Some(SlotDisplayType::Item)
        {
            e.read::<VarInt>()?;
        } else {
            rules.template_down(stacks, e)?;
        }
        Ok(item)
    })?;
    let remaps = stacks.remaps();
    let item = u32::try_from(*display.value()).map_err(|_| MALFORMED)?;
    let item = remaps.item.wire(item)?;
    let potions = remaps
        .potion
        .to()
        .domain_len(remaps.potion.domain())
        .ok_or(TranslateError::Internal)?;
    let potions = i32::try_from(potions).map_err(|_| TranslateError::Internal)?;
    let potion_contents = remaps
        .to
        .data_component_types
        .id(DataComponentType::PotionContents)
        .and_then(|id| i32::try_from(id).ok())
        .ok_or(TranslateError::Internal)?;
    e.remove(&display)?;
    e.insert(
        &at,
        &(
            target_slot_display(remaps, SlotDisplayType::Composite)?,
            VarInt(potions),
        ),
    )?;
    let stack = [
        target_slot_display(remaps, SlotDisplayType::ItemStack)?,
        ONE,
        VarInt(item),
        ONE,
        NONE,
        VarInt(potion_contents),
    ];
    (0..potions).try_for_each(|potion| e.insert(&at, &(stack, PRESENT, VarInt(potion), ABSENT)))
}
