use core::fmt;

use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_command_tree::{ArgumentForm, ArgumentTable};
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_enchantment_key::enchantment_entity_effect_type_keys::EnchantmentEntityEffectType;
use mcrs_minecraft_enchantment_key::enchantment_level_based_value_type_keys::EnchantmentLevelBasedValueType;
use mcrs_minecraft_enchantment_key::enchantment_location_based_effect_type_keys::EnchantmentLocationBasedEffectType;
use mcrs_minecraft_enchantment_key::enchantment_value_effect_type_keys::EnchantmentValueEffectType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_game_registries::test_environment_definition_type_keys::TestEnvironmentDefinitionType;
use mcrs_minecraft_item_component_key::consume_effect_type_keys::ConsumeEffectType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_stack_wire::WireError;
use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_item_table::DefaultHistory;
use mcrs_minecraft_item_table::DefaultPatches;
use mcrs_minecraft_particle::OptionsTable;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;
use mcrs_minecraft_predicate_key::custom_stat_keys::CustomStat;
use mcrs_minecraft_predicate_key::entity_sub_predicate_type_keys::EntitySubPredicateType;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::PacketSide;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol::nbt;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol::table::same_bytes;
use mcrs_minecraft_recipe_key::slot_display_keys::SlotDisplayType;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_static_registry::KeyOrder;

use mcrs_minecraft_protocol_field::EntityDataTable;
use mcrs_minecraft_protocol_field::EntityDataValue;
use mcrs_minecraft_protocol_field::IdValue;

#[derive(Clone, Copy, Debug)]
pub enum Layout {
    Bool,
    Fixed(u16),
    Text(TextForm),
    Id(IdKind),
    IdHolder(IdKind, &'static Layout),
    VarInt,
    VarLong,
    String(u32),
    Bytes,
    Nbt,
    NbtOrEnd,
    Stack,
    Template,
    Optional(&'static Layout),
    List(&'static Layout),
    Repeat(u16, &'static Layout),
    Record(&'static [Layout]),
    Holder(&'static Layout),
    HolderSet,
    Switch(&'static [Layout]),
    EntityData(EntityDataTable),
    Flags {
        width: FlagWidth,
        fields: &'static [When],
    },
    Masked {
        bits: u8,
        head: &'static Layout,
        fields: &'static [Layout],
    },
    Terminated {
        end: u8,
        item: &'static Layout,
    },
    Continued(&'static Layout),
    Counted {
        shift: u8,
        none: &'static Layout,
        head: &'static Layout,
        item: &'static Layout,
    },
    Sized(&'static Layout),
    UntilEnd(&'static Layout),
    Paletted(Palette),
    PackedVector,
    Rest,
    Undescribed(&'static str),
}

pub(crate) const UUID: Layout = Layout::Fixed(16);
pub(crate) const I8: Layout = Layout::Fixed(1);
pub(crate) const I16: Layout = Layout::Fixed(2);
pub(crate) const I32: Layout = Layout::Fixed(4);
pub(crate) const I64: Layout = Layout::Fixed(8);
pub(crate) const F32: Layout = I32;
pub(crate) const F64: Layout = I64;
pub(crate) const POSITION: Layout = I64;
pub(crate) const IDENTIFIER: Layout = Layout::String(32767);
pub(crate) const STRING: Layout = Layout::String(32767);
pub(crate) const TEXT: Layout = Layout::Text(TextForm::Component);
const INLINE_PAINTING_VARIANT: Layout = Layout::Holder(&Layout::Record(&[
    Layout::VarInt,
    Layout::VarInt,
    IDENTIFIER,
    Layout::Optional(&TEXT),
    Layout::Optional(&TEXT),
]));
pub(crate) const JSON_TEXT_LENGTH: u32 = 262_144;
pub(crate) const EMPTY: Layout = Layout::Record(&[]);
pub(crate) const ANGLE: Layout = I8;
pub(crate) const BYTE: Layout = I8;

const fn bounds(value: &'static [When]) -> Layout {
    Layout::Flags {
        width: FlagWidth::Byte,
        fields: value,
    }
}

const BOUNDS_4: Layout = bounds(&[When::set(0x01, I32), When::set(0x02, I32)]);
const BOUNDS_8: Layout = bounds(&[When::set(0x01, I64), When::set(0x02, I64)]);

const fn argument_layout(form: ArgumentForm) -> Layout {
    match form {
        ArgumentForm::Plain => EMPTY,
        ArgumentForm::Range(4) => BOUNDS_4,
        ArgumentForm::Range(8) => BOUNDS_8,
        ArgumentForm::Range(_) => Layout::Undescribed("the bounds of a command argument"),
        ArgumentForm::Fixed(4) => I32,
        ArgumentForm::Fixed(_) => Layout::Undescribed("a fixed command argument"),
        ArgumentForm::Flags => BYTE,
        ArgumentForm::Bool => Layout::Bool,
        ArgumentForm::Pattern => Layout::Record(&[STRING, Layout::Optional(&TEXT)]),
        ArgumentForm::VarInt => Layout::VarInt,
        ArgumentForm::Registry(_) => IDENTIFIER,
    }
}

pub(crate) const fn argument_layouts<const N: usize>(table: &ArgumentTable) -> [Layout; N] {
    let mut layouts = [EMPTY; N];
    let mut rest = layouts.as_mut_slice();
    let mut id = 0;
    while let [layout, tail @ ..] = rest {
        if let Some(form) = table.form(id) {
            *layout = argument_layout(form);
        }
        rest = tail;
        id += 1;
    }
    layouts
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextForm {
    Component,
    Json,
    Dialog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdKind {
    Block,
    BlockState,
    Item,
    EntityType,
    SoundEvent,
    ParticleType,
    Menu,
    MobEffect,
}

#[derive(Clone, Copy, Debug)]
pub enum Leaf {
    Text(TextForm),
    Id(IdKind),
    IdHolder(IdKind, &'static Layout),
    Stack,
    Template,
    EntityData(EntityDataTable),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visited {
    Read,
    Skipped,
}

pub trait Visit<'a> {
    type Error: From<LayoutError>;

    fn leaf(&mut self, leaf: Leaf, input: &mut &'a [u8]) -> Result<Visited, Self::Error> {
        let _ = (leaf, input);
        Ok(Visited::Skipped)
    }

    fn component(&mut self, kind: u16) {
        let _ = kind;
    }
}

impl<F: FnMut(u16)> Visit<'_> for F {
    type Error = LayoutError;

    fn component(&mut self, kind: u16) {
        self(kind);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PacketLayout {
    pub name: &'static str,
    pub layout: Layout,
    pub edited: bool,
}

impl PacketLayout {
    #[must_use]
    pub(crate) const fn new(name: &'static str, layout: Layout) -> Self {
        Self {
            name,
            layout,
            edited: edited(&layout, LEAF_DEPTH),
        }
    }
}

const LEAF_DEPTH: u8 = 12;

const fn leaf(layout: &Layout) -> bool {
    matches!(
        layout,
        Layout::Text(_)
            | Layout::Id(_)
            | Layout::IdHolder(..)
            | Layout::Stack
            | Layout::Template
            | Layout::EntityData(_)
    )
}

const fn any_leaf(layouts: &[Layout]) -> bool {
    let mut rest = layouts;
    while let [layout, tail @ ..] = rest {
        if leaf(layout) {
            return true;
        }
        rest = tail;
    }
    false
}

const fn any_edited(layouts: &[Layout], depth: u8) -> bool {
    if any_leaf(layouts) {
        return true;
    }
    let mut rest = layouts;
    while let [layout, tail @ ..] = rest {
        if edited(layout, depth) {
            return true;
        }
        rest = tail;
    }
    false
}

const fn any_when(fields: &[When], depth: u8) -> bool {
    let mut rest = fields;
    while let [field, tail @ ..] = rest {
        if edited(&field.layout, depth) {
            return true;
        }
        rest = tail;
    }
    false
}

const fn edited(layout: &Layout, depth: u8) -> bool {
    if leaf(layout) {
        return true;
    }
    let Some(depth) = depth.checked_sub(1) else {
        return false;
    };
    match layout {
        Layout::Optional(item)
        | Layout::List(item)
        | Layout::Repeat(_, item)
        | Layout::Holder(item)
        | Layout::Continued(item)
        | Layout::Sized(item)
        | Layout::UntilEnd(item)
        | Layout::Terminated { item, .. } => edited(item, depth),
        Layout::Record(fields) | Layout::Switch(fields) => any_edited(fields, depth),
        Layout::Flags { fields, .. } => any_when(fields, depth),
        Layout::Masked { head, fields, .. } => edited(head, depth) || any_edited(fields, depth),
        Layout::Counted {
            none, head, item, ..
        } => edited(none, depth) || edited(head, depth) || edited(item, depth),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PacketTable {
    pub state: ConnectionState,
    pub side: PacketSide,
    pub packets: &'static [PacketLayout],
}

#[derive(Clone, Copy, Debug)]
pub struct Layouts {
    pub protocol: i32,
    pub base: Option<&'static Layouts>,
    pub command_arguments: &'static ArgumentTable,
    pub stacks: ShapeTable<'static>,
    pub entity_data: EntityDataTable,
    pub items: Option<&'static KeyOrder<Item>>,
    pub data_component_types: Option<&'static KeyOrder<DataComponentType>>,
    pub data_component_predicate_types: Option<&'static KeyOrder<DataComponentPredicateType>>,
    pub entity_types: Option<&'static KeyOrder<EntityType>>,
    pub block_entity_types: Option<&'static KeyOrder<BlockEntityType>>,
    pub particle_types: Option<&'static KeyOrder<ParticleType>>,
    pub slot_displays: Option<&'static KeyOrder<SlotDisplayType>>,
    pub attributes: Option<&'static KeyOrder<Attribute>>,
    pub environment_attributes: Option<&'static KeyOrder<EnvironmentAttribute>>,
    pub test_environment_definition_types: Option<&'static KeyOrder<TestEnvironmentDefinitionType>>,
    pub entity_sub_predicate_types: Option<&'static KeyOrder<EntitySubPredicateType>>,
    pub custom_stats: Option<&'static KeyOrder<CustomStat>>,
    pub enchantment_effect_component_types:
        Option<&'static KeyOrder<EnchantmentEffectComponentType>>,
    pub enchantment_entity_effect_types: Option<&'static KeyOrder<EnchantmentEntityEffectType>>,
    pub enchantment_level_based_value_types:
        Option<&'static KeyOrder<EnchantmentLevelBasedValueType>>,
    pub enchantment_location_based_effect_types:
        Option<&'static KeyOrder<EnchantmentLocationBasedEffectType>>,
    pub enchantment_value_effect_types: Option<&'static KeyOrder<EnchantmentValueEffectType>>,
    pub consume_effect_types: Option<&'static KeyOrder<ConsumeEffectType>>,
    pub decorated_pot_patterns: Option<&'static [&'static str]>,
    pub default_patches: Option<&'static DefaultPatches>,
    pub component_defaults: Option<&'static DefaultHistory>,
    pub tables: &'static [PacketTable],
    pub index: PacketIndex,
    pub particles: Option<&'static OptionsTable>,
    pub level_particles_head: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyTable {
    Attribute,
    BlockEntityType,
    DataComponentPredicateType,
    EnchantmentEffectComponentType,
    EnchantmentEntityEffectType,
    EnchantmentLevelBasedValueType,
    EnchantmentLocationBasedEffectType,
    EnchantmentValueEffectType,
    EnvironmentAttribute,
    TestEnvironmentDefinitionType,
}

impl Layouts {
    #[must_use]
    pub fn keys(&self, table: KeyTable) -> Option<&'static [&'static str]> {
        match table {
            KeyTable::Attribute => self.attributes.map(KeyOrder::names),
            KeyTable::BlockEntityType => self.block_entity_types.map(KeyOrder::names),
            KeyTable::DataComponentPredicateType => {
                self.data_component_predicate_types.map(KeyOrder::names)
            }
            KeyTable::EnchantmentEffectComponentType => {
                self.enchantment_effect_component_types.map(KeyOrder::names)
            }
            KeyTable::EnchantmentEntityEffectType => {
                self.enchantment_entity_effect_types.map(KeyOrder::names)
            }
            KeyTable::EnchantmentLevelBasedValueType => self
                .enchantment_level_based_value_types
                .map(KeyOrder::names),
            KeyTable::EnchantmentLocationBasedEffectType => self
                .enchantment_location_based_effect_types
                .map(KeyOrder::names),
            KeyTable::EnchantmentValueEffectType => {
                self.enchantment_value_effect_types.map(KeyOrder::names)
            }
            KeyTable::EnvironmentAttribute => self.environment_attributes.map(KeyOrder::names),
            KeyTable::TestEnvironmentDefinitionType => {
                self.test_environment_definition_types.map(KeyOrder::names)
            }
        }
    }

    fn names(&self, table: NameTable) -> Option<&'static [&'static str]> {
        match table {
            NameTable::Attribute => self.attributes.map(KeyOrder::names),
            NameTable::BlockEntityType => self.block_entity_types.map(KeyOrder::names),
            NameTable::ConsumeEffectType => self.consume_effect_types.map(KeyOrder::names),
            NameTable::DataComponentPredicateType => {
                self.data_component_predicate_types.map(KeyOrder::names)
            }
            NameTable::DataComponentType => self.data_component_types.map(KeyOrder::names),
            NameTable::DecoratedPotPattern => self.decorated_pot_patterns,
            NameTable::EntityType => self.entity_types.map(KeyOrder::names),
            _ => None,
        }
    }
}

impl NameLookup for Layouts {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        let at = self.names(table)?.iter().position(|key| name == *key)?;
        u16::try_from(at).ok()
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        let key = self.names(table)?.get(usize::from(id))?;
        ResourceLocation::read(key).ok()
    }

    fn tag_id(&self, _table: NameTable, _name: ResourceLocation<'_>) -> Option<u16> {
        None
    }

    fn tag_name(&self, _table: NameTable, _id: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}

const SLOTS: usize = 10;

const fn slot(state: ConnectionState, side: PacketSide) -> usize {
    state as usize * 2 + side as usize
}

const fn slot_state(slot: usize) -> ConnectionState {
    match slot / 2 {
        0 => ConnectionState::Handshaking,
        1 => ConnectionState::Status,
        2 => ConnectionState::Login,
        3 => ConnectionState::Configuration,
        _ => ConnectionState::Game,
    }
}

const fn slot_side(slot: usize) -> PacketSide {
    if slot & 1 == 0 {
        PacketSide::Clientbound
    } else {
        PacketSide::Serverbound
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PacketIndex {
    tables: [&'static [Option<&'static PacketLayout>]; SLOTS],
}

impl PacketIndex {
    pub(crate) const fn size(names: &[&'static [PacketNames]; 2]) -> usize {
        let mut size = 0;
        let mut slot = 0;
        while slot < SLOTS {
            size += table_names(names, slot_state(slot), slot_side(slot)).len();
            slot += 1;
        }
        size
    }

    pub(crate) const fn resolve<const N: usize>(
        names: &[&'static [PacketNames]; 2],
        tables: &'static [PacketTable],
        base: Option<&'static Layouts>,
    ) -> [Option<&'static PacketLayout>; N] {
        let mut out = [None; N];
        let mut slots = out.as_mut_slice();
        let mut at = 0;
        while at < SLOTS {
            let (state, side) = (slot_state(at), slot_side(at));
            let mut packet_names = table_names(names, state, side);
            while let [name, name_tail @ ..] = packet_names {
                let [out_slot, slot_tail @ ..] = slots else {
                    return out;
                };
                *out_slot = lookup(tables, base, state, side, name);
                slots = slot_tail;
                packet_names = name_tail;
            }
            at += 1;
        }
        out
    }

    pub(crate) const fn new(
        names: &[&'static [PacketNames]; 2],
        packets: &'static [Option<&'static PacketLayout>],
    ) -> Self {
        let mut tables: [&'static [Option<&'static PacketLayout>]; SLOTS] = [&[]; SLOTS];
        let mut rest = packets;
        let mut at = 0;
        let mut slots = tables.as_mut_slice();
        while let [out, slot_tail @ ..] = slots {
            let Some((head, tail)) =
                rest.split_at_checked(table_names(names, slot_state(at), slot_side(at)).len())
            else {
                break;
            };
            *out = head;
            rest = tail;
            slots = slot_tail;
            at += 1;
        }
        Self { tables }
    }
}

const fn table_names(
    names: &[&'static [PacketNames]; 2],
    state: ConnectionState,
    side: PacketSide,
) -> &'static [&'static str] {
    let wanted = slot(state, side);
    let mut sides = names.as_slice();
    while let [side_names, side_tail @ ..] = sides {
        let mut entries: &'static [PacketNames] = side_names;
        while let [entry, tail @ ..] = entries {
            if slot(entry.state, entry.side) == wanted {
                return entry.names;
            }
            entries = tail;
        }
        sides = side_tail;
    }
    &[]
}

const fn lookup(
    tables: &'static [PacketTable],
    base: Option<&'static Layouts>,
    state: ConnectionState,
    side: PacketSide,
    name: &str,
) -> Option<&'static PacketLayout> {
    let wanted = slot(state, side);
    let mut tables = tables;
    let mut base = base;
    loop {
        let mut rest = tables;
        while let [candidate, tail @ ..] = rest {
            if slot(candidate.state, candidate.side) == wanted {
                let mut packets = candidate.packets;
                while let [packet, packet_tail @ ..] = packets {
                    if same_bytes(packet.name.as_bytes(), name.as_bytes()) {
                        return Some(packet);
                    }
                    packets = packet_tail;
                }
                break;
            }
            rest = tail;
        }
        let Some(next) = base else {
            return None;
        };
        tables = next.tables;
        base = next.base;
    }
}

impl Layouts {
    #[must_use]
    pub fn component_id(&self, component: DataComponentType) -> Option<u16> {
        self.data_component_types?.id_u16(component)
    }

    #[must_use]
    pub fn component_type(&self, id: u32) -> Option<DataComponentType> {
        self.data_component_types?.key(id)
    }

    #[must_use]
    pub fn packet(
        &self,
        state: ConnectionState,
        side: PacketSide,
        id: i32,
    ) -> Option<&'static PacketLayout> {
        let index = usize::try_from(id).ok()?;
        self.index
            .tables
            .get(slot(state, side))?
            .get(index)
            .copied()
            .flatten()
    }

    #[must_use]
    pub fn profile(&self) -> Option<u16> {
        match self.data_component_types {
            Some(order) => order.id_u16(DataComponentType::Profile),
            None => Some(DataComponentType::Profile.id().number()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagWidth {
    Byte,
    Int,
}

#[derive(Clone, Copy, Debug)]
pub struct When {
    pub mask: u32,
    pub value: u32,
    pub layout: Layout,
}

impl When {
    #[must_use]
    pub(crate) const fn always(layout: Layout) -> Self {
        Self {
            mask: 0,
            value: 0,
            layout,
        }
    }

    #[must_use]
    pub const fn set(mask: u32, layout: Layout) -> Self {
        Self {
            mask,
            value: mask,
            layout,
        }
    }

    #[must_use]
    pub(crate) const fn equal(mask: u32, value: u32, layout: Layout) -> Self {
        Self {
            mask,
            value,
            layout,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub entries: u32,
    pub min_indirect: u8,
    pub max_indirect: u8,
    pub direct: DirectBits,
    pub longs: LongCount,
}

#[derive(Clone, Copy, Debug)]
pub enum DirectBits {
    Fixed(u8),
    Declared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LongCount {
    Prefixed,
    Computed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    UnexpectedEnd,
    BadBool(u8),
    BadTag(i32),
    BadLength(i32),
    BadLongCount { declared: i32, expected: u32 },
    Nbt,
    Stack(WireError),
    Undescribed(&'static str),
    SizedLeftover(usize),
    Leftover(usize),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEnd => f.write_str("the body ends inside a field"),
            Self::BadBool(byte) => write!(f, "a bool is {byte}"),
            Self::BadTag(tag) => write!(f, "no case for the tag {tag}"),
            Self::BadLength(length) => write!(f, "the length {length} is out of range"),
            Self::BadLongCount { declared, expected } => {
                write!(f, "a container has {declared} longs, not {expected}")
            }
            Self::Nbt => f.write_str("an NBT tag does not decode"),
            Self::Stack(error) => write!(f, "an item stack does not decode: {error:?}"),
            Self::Undescribed(what) => write!(f, "no layout describes {what}"),
            Self::SizedLeftover(count) => write!(f, "{count} bytes are left in a sized field"),
            Self::Leftover(count) => write!(f, "{count} bytes are left after the body"),
        }
    }
}

impl core::error::Error for LayoutError {}

pub struct Walker<'t, V> {
    stacks: ShapeTable<'t>,
    visitor: V,
}

impl<'t, V> Walker<'t, V> {
    pub fn new(stacks: ShapeTable<'t>, visitor: V) -> Self {
        Self { stacks, visitor }
    }

    pub fn body<'a>(&mut self, layout: &Layout, mut input: &'a [u8]) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        self.walk(layout, &mut input)?;
        if input.is_empty() {
            Ok(())
        } else {
            Err(LayoutError::Leftover(input.len()).into())
        }
    }

    fn visit<'a>(&mut self, leaf: Leaf, input: &mut &'a [u8]) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        if self.visitor.leaf(leaf, input)? == Visited::Read {
            return Ok(());
        }
        match leaf {
            Leaf::Text(TextForm::Component | TextForm::Dialog) => self.walk(&Layout::Nbt, input),
            Leaf::Text(TextForm::Json) => self.walk(&Layout::String(JSON_TEXT_LENGTH), input),
            Leaf::Id(_) => Ok(var_int(input).map(drop)?),
            Leaf::IdHolder(_, inline) => self.walk(&Layout::Holder(inline), input),
            Leaf::Stack => self.stack(input),
            Leaf::Template => self.template(input),
            Leaf::EntityData(table) => {
                let tag = var_int(input)?;
                let value = table.value(tag).ok_or(LayoutError::BadTag(tag))?;
                self.entity_data(value, input)
            }
        }
    }

    pub fn walk<'a>(&mut self, layout: &Layout, input: &mut &'a [u8]) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        match layout {
            Layout::Text(form) => self.visit(Leaf::Text(*form), input),
            Layout::Id(kind) => self.visit(Leaf::Id(*kind), input),
            Layout::IdHolder(kind, inline) => self.visit(Leaf::IdHolder(*kind, inline), input),
            Layout::Stack => self.visit(Leaf::Stack, input),
            Layout::Template => self.visit(Leaf::Template, input),
            Layout::EntityData(table) => self.visit(Leaf::EntityData(*table), input),
            Layout::NbtOrEnd => match input.split_first() {
                Some((0, rest)) => {
                    *input = rest;
                    Ok(())
                }
                _ => self.walk(&Layout::Nbt, input),
            },
            Layout::Optional(item) => {
                if boolean(input)? {
                    self.walk(item, input)?;
                }
                Ok(())
            }
            Layout::List(item) => {
                let count = length(input)?;
                self.repeat(item, count, input)
            }
            Layout::Repeat(count, item) => self.repeat(item, usize::from(*count), input),
            Layout::Record(fields) => fields.iter().try_for_each(|field| self.walk(field, input)),
            Layout::Holder(inline) => match var_int(input)? {
                0 => self.walk(inline, input),
                id if id > 0 => Ok(()),
                id => Err(LayoutError::BadTag(id).into()),
            },
            Layout::Switch(cases) => {
                let tag = var_int(input)?;
                let case = usize::try_from(tag)
                    .ok()
                    .and_then(|index| cases.get(index))
                    .ok_or(LayoutError::BadTag(tag))?;
                self.walk(case, input)
            }
            Layout::Flags { width, fields } => self.flags(*width, fields, input),
            Layout::Masked { bits, head, fields } => self.masked(*bits, head, fields, input),
            Layout::Terminated { end, item } => loop {
                if byte(input)? == *end {
                    return Ok(());
                }
                self.walk(item, input)?;
            },
            Layout::Continued(item) => loop {
                let head = byte(input)?;
                self.walk(item, input)?;
                if head & 0x80 == 0 {
                    return Ok(());
                }
            },
            Layout::Counted {
                shift,
                none,
                head,
                item,
            } => self.counted(*shift, [none, head, item], input),
            Layout::Sized(inner) => self.sized(inner, input),
            Layout::UntilEnd(item) => {
                while !input.is_empty() {
                    self.walk(item, input)?;
                }
                Ok(())
            }
            Layout::Bool => match take(input, 1)? {
                [0 | 1] => Ok(()),
                [byte, ..] => Err(LayoutError::BadBool(*byte).into()),
                [] => Err(LayoutError::UnexpectedEnd.into()),
            },
            Layout::Fixed(count) => Ok(take(input, usize::from(*count)).map(drop)?),
            Layout::VarInt => Ok(var_int(input).map(drop)?),
            Layout::VarLong => Ok(VarLong::decode(input)
                .map(drop)
                .map_err(|_| LayoutError::UnexpectedEnd)?),
            Layout::String(max) => Ok(string(input, *max)?),
            Layout::Bytes => {
                let count = length(input)?;
                Ok(take(input, count).map(drop)?)
            }
            Layout::Nbt => Ok(nbt::split_wire(input)
                .map(drop)
                .map_err(|_| LayoutError::Nbt)?),
            Layout::HolderSet => Ok(holder_set(input)?),
            Layout::Paletted(palette) => Ok(paletted(palette, input)?),
            Layout::PackedVector => Ok(packed_vector(input)?),
            Layout::Rest => {
                *input = &[];
                Ok(())
            }
            Layout::Undescribed(what) => Err(LayoutError::Undescribed(what).into()),
        }
    }

    fn entity_data<'a>(
        &mut self,
        value: EntityDataValue,
        input: &mut &'a [u8],
    ) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        match value {
            EntityDataValue::Bool => self.walk(&Layout::Bool, input),
            EntityDataValue::Fixed(count) => Ok(take(input, count).map(drop)?),
            EntityDataValue::OptionalFixed(count) => {
                if boolean(input)? {
                    take(input, count)?;
                }
                Ok(())
            }
            EntityDataValue::VarInt
            | EntityDataValue::Id(IdValue::BlockState | IdValue::OptionalBlockState) => {
                Ok(var_int(input).map(drop)?)
            }
            EntityDataValue::VarInts(count) => self.repeat(&Layout::VarInt, count, input),
            EntityDataValue::VarLong => self.walk(&Layout::VarLong, input),
            EntityDataValue::String => self.walk(&STRING, input),
            EntityDataValue::Text | EntityDataValue::Compound => self.walk(&Layout::Nbt, input),
            EntityDataValue::InlinePaintingVariant => self.walk(&INLINE_PAINTING_VARIANT, input),
            EntityDataValue::OptionalText => self.walk(&Layout::Optional(&Layout::Nbt), input),
            EntityDataValue::OptionalGlobalPos => self.walk(
                &Layout::Optional(&Layout::Record(&[IDENTIFIER, POSITION])),
                input,
            ),
            EntityDataValue::Id(IdValue::Stack) => self.stack(input),
            EntityDataValue::Id(IdValue::Particle) => {
                Err(LayoutError::Undescribed("the options of a particle").into())
            }
            EntityDataValue::Particles => {
                Err(LayoutError::Undescribed("a list of particles").into())
            }
            EntityDataValue::Id(IdValue::Profile) => {
                Err(LayoutError::Undescribed("a resolvable profile").into())
            }
        }
    }

    fn flags<'a>(
        &mut self,
        width: FlagWidth,
        fields: &[When],
        input: &mut &'a [u8],
    ) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        let flags = match width {
            FlagWidth::Byte => u32::from(byte(input)?),
            FlagWidth::Int => u32::from_be_bytes(array(input)?),
        };
        fields
            .iter()
            .filter(|field| flags & field.mask == field.value)
            .try_for_each(|field| self.walk(&field.layout, input))
    }

    fn counted<'a>(
        &mut self,
        shift: u8,
        [none, head, item]: [&Layout; 3],
        input: &mut &'a [u8],
    ) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        let packed = var_int(input)?;
        let count = u32::from_ne_bytes(packed.to_ne_bytes())
            .checked_shr(u32::from(shift))
            .unwrap_or(0);
        if count == 0 {
            return self.walk(none, input);
        }
        self.walk(head, input)?;
        let count = usize::try_from(count).map_err(|_| LayoutError::BadLength(packed))?;
        self.repeat(item, count, input)
    }

    fn sized<'a>(&mut self, inner: &Layout, input: &mut &'a [u8]) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        let count = length(input)?;
        let mut region = take(input, count)?;
        self.walk(inner, &mut region)?;
        if region.is_empty() {
            Ok(())
        } else {
            Err(LayoutError::SizedLeftover(region.len()).into())
        }
    }

    fn repeat<'a>(
        &mut self,
        item: &Layout,
        count: usize,
        input: &mut &'a [u8],
    ) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        (0..count).try_for_each(|_| self.walk(item, input))
    }

    fn masked<'a>(
        &mut self,
        bits: u8,
        head: &Layout,
        fields: &[Layout],
        input: &mut &'a [u8],
    ) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        let mask_bytes = take(input, usize::from((u16::from(bits) + 7) >> 3))?;
        let selected = |index: usize| {
            mask_bytes
                .get(index / 8)
                .is_some_and(|byte| byte & (1 << (index % 8)) != 0)
        };
        let count = length(input)?;
        for _ in 0..count {
            self.walk(head, input)?;
            for (index, field) in fields.iter().enumerate() {
                if selected(index) {
                    self.walk(field, input)?;
                }
            }
        }
        Ok(())
    }

    fn template<'a>(&mut self, input: &mut &'a [u8]) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        let mut peek = *input;
        match var_int(&mut peek)? {
            item if item > 0 => self.stack(input),
            item => Err(LayoutError::BadTag(item).into()),
        }
    }

    fn stack<'a>(&mut self, input: &mut &'a [u8]) -> Result<(), V::Error>
    where
        V: Visit<'a>,
    {
        let visitor = &mut self.visitor;
        scan_wire(
            &self.stacks,
            input,
            &mut |kind, _| visitor.component(kind.0),
            &mut |_| {},
        )
        .map(drop)
        .map_err(|error| LayoutError::Stack(error).into())
    }
}

fn holder_set(input: &mut &[u8]) -> Result<(), LayoutError> {
    match var_int(input)? {
        0 => string(input, 32767),
        size if size > 0 => (1..size).try_for_each(|_| var_int(input).map(drop)),
        size => Err(LayoutError::BadLength(size)),
    }
}

fn take<'a>(input: &mut &'a [u8], count: usize) -> Result<&'a [u8], LayoutError> {
    let (head, rest) = input
        .split_at_checked(count)
        .ok_or(LayoutError::UnexpectedEnd)?;
    *input = rest;
    Ok(head)
}

fn array<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], LayoutError> {
    let (head, rest) = input
        .split_first_chunk::<N>()
        .ok_or(LayoutError::UnexpectedEnd)?;
    *input = rest;
    Ok(*head)
}

fn byte(input: &mut &[u8]) -> Result<u8, LayoutError> {
    array::<1>(input).map(|[byte]| byte)
}

fn boolean(input: &mut &[u8]) -> Result<bool, LayoutError> {
    match byte(input)? {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(LayoutError::BadBool(other)),
    }
}

fn var_int(input: &mut &[u8]) -> Result<i32, LayoutError> {
    VarInt::decode(input)
        .map(|VarInt(value)| value)
        .map_err(|_| LayoutError::UnexpectedEnd)
}

fn length(input: &mut &[u8]) -> Result<usize, LayoutError> {
    let value = var_int(input)?;
    usize::try_from(value)
        .ok()
        .filter(|count| *count <= input.len())
        .ok_or(LayoutError::BadLength(value))
}

fn string(input: &mut &[u8], max: u32) -> Result<(), LayoutError> {
    let count = length(input)?;
    let text = take(input, count)?;
    let text = core::str::from_utf8(text).map_err(|_| LayoutError::BadLength(-1))?;
    let max = usize::try_from(max).map_err(|_| LayoutError::BadLength(-1))?;
    if text.encode_utf16().nth(max).is_some() {
        return Err(LayoutError::BadLength(-1));
    }
    Ok(())
}

fn paletted(palette: &Palette, input: &mut &[u8]) -> Result<(), LayoutError> {
    let declared = byte(input)?;
    let bits = match declared {
        0 => {
            var_int(input)?;
            0
        }
        bits if bits <= palette.max_indirect => {
            let count = length(input)?;
            (0..count).try_for_each(|_| var_int(input).map(drop))?;
            bits.max(palette.min_indirect)
        }
        _ => match palette.direct {
            DirectBits::Fixed(bits) => bits,
            DirectBits::Declared => declared,
        },
    };
    let expected = match bits {
        0 => 0,
        bits => {
            let per_long = 64 / u32::from(bits);
            (palette.entries + per_long - 1)
                .checked_div(per_long)
                .ok_or(LayoutError::BadLength(i32::from(bits)))?
        }
    };
    let longs = match palette.longs {
        LongCount::Computed => expected,
        LongCount::Prefixed => {
            let declared = var_int(input)?;
            if u32::try_from(declared).ok() != Some(expected) {
                return Err(LayoutError::BadLongCount { declared, expected });
            }
            expected
        }
    };
    let longs = usize::try_from(longs).map_err(|_| LayoutError::BadLength(-1))?;
    take(input, longs.saturating_mul(8)).map(drop)
}

fn packed_vector(input: &mut &[u8]) -> Result<(), LayoutError> {
    const CONTINUATION: u8 = 4;
    let lowest = byte(input)?;
    if lowest == 0 {
        return Ok(());
    }
    take(input, 5)?;
    if lowest & CONTINUATION != 0 {
        var_int(input)?;
    }
    Ok(())
}
