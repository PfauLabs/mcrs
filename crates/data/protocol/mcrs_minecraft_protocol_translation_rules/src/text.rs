use crate::chunk::child_mut;
use alloc::format;
use alloc::string::{String, ToString};
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_tag};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::{WireNbt, WireString, split_wire_strings, without_nbt_budget};
use mcrs_minecraft_protocol::wire::VarInt;
use mcrs_minecraft_protocol_translation_core::Records;
use mcrs_minecraft_protocol_translation_core::{Editor, Edits, Part};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_text::{ItemHover, Text, parse_hyphenated_uuid};

const UUID_INTS: usize = 4;
const SOUND_ID: &str = "sound_id";

const HOVER_EVENT: &str = "hover_event";
const ACTION: &str = "action";
const SHOW_ITEM: &str = "show_item";
const SHOW_ENTITY: &str = "show_entity";
const SHOW_TEXT: &str = "show_text";
const ID: &str = "id";
const COMPONENTS: &str = "components";
const NAME: &str = "name";
const UUID: &str = "uuid";
const VALUE: &str = "value";
const EXTRA: &str = "extra";
const WITH: &str = "with";
const SEPARATOR: &str = "separator";
const ITEM: &str = "minecraft:item";
const SIGNATURE_BYTES: usize = 256;
const FILTER_PARTIAL: i32 = 2;
const FILTER_WORD: usize = 8;
const TEAM_ADD: u8 = 0;
const TEAM_CHANGE: u8 = 2;
const OBJECTIVE_ADD: u8 = 0;
const OBJECTIVE_CHANGE: u8 = 2;
const BOSS_ADD: i32 = 0;
const BOSS_UPDATE_NAME: i32 = 3;
const NUMBER_BLANK: i32 = 0;
const NUMBER_STYLED: i32 = 1;
const NUMBER_FIXED: i32 = 2;
const ENTITY_TYPE: &str = "minecraft:entity_type";
const CLICK_EVENT: &str = "click_event";
const SHOW_DIALOG: &str = "show_dialog";
const ATLAS: &str = "atlas";
const NAMESPACE: &str = "minecraft:";
const REMOVED: char = '!';
const TYPE: &str = "type";
const DIALOG: &str = "dialog";
const DIALOGS: &str = "dialogs";
const TITLE: &str = "title";
const EXTERNAL_TITLE: &str = "external_title";
const BODY: &str = "body";
const CONTENTS: &str = "contents";
const DESCRIPTION: &str = "description";
const ITEM_FIELD: &str = "item";
const INPUTS: &str = "inputs";
const LABEL: &str = "label";
const OPTIONS: &str = "options";
const DISPLAY: &str = "display";
const TOOLTIP: &str = "tooltip";
const YES: &str = "yes";
const NO: &str = "no";
const ACTIONS: &str = "actions";
const EXIT_ACTION: &str = "exit_action";
const UUID_BYTES: usize = 16;
const CHAT_DECORATIONS: usize = 2;
const ADD_PLAYER: u8 = 1;
const INITIALIZE_CHAT: u8 = 1 << 1;
const UPDATE_GAME_MODE: u8 = 1 << 2;
const UPDATE_LISTED: u8 = 1 << 3;
const UPDATE_LATENCY: u8 = 1 << 4;
const UPDATE_DISPLAY_NAME: u8 = 1 << 5;
const UPDATE_LIST_ORDER: u8 = 1 << 6;
const UPDATE_HAT: u8 = 1 << 7;

pub struct KeySubstitute {
    pub key: &'static str,
    pub registry: &'static str,
    pub substitute: &'static str,
}

pub struct ComponentDefaults {
    pub component: &'static str,
    pub items: DefaultItems,
}

#[derive(Clone, Copy)]
pub enum DefaultItems {
    Every,
    Listed(&'static [&'static str]),
}

impl ComponentDefaults {
    #[must_use]
    pub fn counted(table: &[Self], item: &str, key: &str) -> bool {
        let Some(removed) = key.strip_prefix(REMOVED) else {
            return true;
        };
        let item = bare(item);
        table
            .iter()
            .find(|row| bare(row.component) == bare(removed))
            .is_some_and(|row| match row.items {
                DefaultItems::Every => true,
                DefaultItems::Listed(items) => items
                    .binary_search_by(|listed| bare(listed).cmp(item))
                    .is_ok(),
            })
    }
}

impl KeySubstitute {
    #[must_use]
    pub fn rows<'a>(table: &'a [Self], key: &str) -> &'a [Self] {
        let start = table.partition_point(|row| row.key < key);
        let end = table.partition_point(|row| row.key <= key);
        table.get(start..end).unwrap_or_default()
    }
}

#[must_use]
pub fn any_uuid(_uuid: Option<&NbtTag>) -> bool {
    true
}

#[must_use]
pub fn int_or_hyphenated_uuid(value: Option<&NbtTag>) -> bool {
    match value {
        Some(NbtTag::IntArray(ints)) => ints.len() == UUID_INTS,
        Some(NbtTag::List(ints)) => {
            ints.len() == UUID_INTS && ints.iter().all(|int| matches!(int, NbtTag::Int(_)))
        }
        Some(NbtTag::String(text)) => parse_hyphenated_uuid(text).is_some(),
        _ => false,
    }
}

#[must_use]
pub fn direct_sound(key: String) -> NbtTag {
    let mut direct = NbtCompound::new();
    direct.put_string(SOUND_ID, key);
    NbtTag::Compound(direct)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TextPacket {
    Text,
    TabList,
    CombatKill,
    OpenScreen,
    DisguisedChat,
    Team,
    BossEvent,
    Objective,
    Score,
    ResourcePackPush,
    PlayerChat(FilterMask),
    PlayerInfoUpdate,
    CommandSuggestions,
    ServerLinks,
    MapItemData,
    Dialog,
    DialogHolder,
    JsonText,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FilterMask {
    Bytes,
    Words,
}

pub struct AtlasSubstitute {
    pub atlas: &'static str,
    pub substitute: &'static str,
}

pub struct Hovers {
    pub keys: &'static [KeySubstitute],
    pub item: fn(&Hovers, &mut NbtCompound) -> HoverItem,
    pub uuid: fn(Option<&NbtTag>) -> bool,
    pub atlases: &'static [AtlasSubstitute],
    pub objects: ObjectContent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverItem {
    Kept(u64),
    Removed,
}

impl HoverItem {
    pub fn components(
        item: &mut NbtCompound,
        map: impl FnOnce(&str, &mut NbtCompound) -> u64,
    ) -> Self {
        let source = item.get_string(ID).unwrap_or_default().to_string();
        match child_mut(item, COMPONENTS) {
            Some(NbtTag::Compound(components)) if !components.is_empty() => {
                Self::Kept(map(&source, components))
            }
            _ => Self::Kept(0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Item,
    Entity,
    Text,
}

struct MappedTag {
    tag: NbtTag,
    dropped: u64,
}

#[derive(Clone, Copy, Default)]
struct Mapped {
    changed: bool,
    dropped: u64,
}

impl Hovers {
    pub fn text<'a, T>(
        &self,
        e: &mut Editor<'a, '_>,
        text: &Part<'a, T>,
    ) -> Result<u64, TranslateError> {
        let mut marked = false;
        let mut rest = text.bytes();
        split_wire_strings(&mut rest, |string| marked |= self.marks_rewrite(string))
            .map_err(|_| MALFORMED)?;
        if !marked {
            return Ok(0);
        }
        let Some(mapped) = self.map_nbt(text.bytes(), Self::walk)? else {
            return Ok(0);
        };
        e.replace(text, &mapped.tag)?;
        Ok(mapped.dropped)
    }

    pub fn tree(&self, text: &mut NbtTag) -> u64 {
        let mut mapped = Mapped::default();
        self.walk(text, &mut mapped);
        mapped.dropped
    }

    pub fn optional_text(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        if *e.read::<u8>()?.value() == 0 {
            return Ok(0);
        }
        let text = e.read::<WireNbt>()?;
        self.text(e, &text)
    }

    fn map_nbt(
        &self,
        span: &[u8],
        map: impl FnOnce(&Self, &mut NbtTag, &mut Mapped),
    ) -> Result<Option<MappedTag>, TranslateError> {
        let mut rest = span;
        let mut tag = without_nbt_budget(|| NbtTag::decode(&mut rest)).map_err(|_| MALFORMED)?;
        let mut mapped = Mapped::default();
        map(self, &mut tag, &mut mapped);
        Ok(mapped.changed.then_some(MappedTag {
            tag,
            dropped: mapped.dropped,
        }))
    }

    pub fn rewrite(
        &self,
        out: &mut Records<'_>,
        edits: &mut Edits,
        id: i32,
        layout: TextPacket,
        body: &[u8],
    ) -> Result<Option<u64>, TranslateError> {
        let start = out.buf.len();
        let mut dropped = None;
        out.edit(edits, id, body, |e| {
            let count = self.packet(layout, e)?;
            if e.changed() {
                dropped = Some(count);
            }
            Ok(())
        })?;
        if dropped.is_none() {
            out.buf.truncate(start);
        }
        Ok(dropped)
    }

    pub fn packet(
        &self,
        layout: TextPacket,
        e: &mut Editor<'_, '_>,
    ) -> Result<u64, TranslateError> {
        match layout {
            TextPacket::Text => self.next_text(e),
            TextPacket::TabList => Ok(self.next_text(e)?.saturating_add(self.next_text(e)?)),
            TextPacket::CombatKill => {
                e.read::<VarInt>()?;
                self.next_text(e)
            }
            TextPacket::OpenScreen => {
                e.read::<VarInt>()?;
                e.read::<VarInt>()?;
                self.next_text(e)
            }
            TextPacket::DisguisedChat => Ok(self.next_text(e)?.saturating_add(self.chat_names(e)?)),
            TextPacket::Team => {
                e.read::<&[u8]>()?;
                let method = *e.read::<u8>()?.value();
                if method != TEAM_ADD && method != TEAM_CHANGE {
                    return Ok(0);
                }
                let mut dropped = 0u64;
                for _ in 0..3 {
                    dropped = dropped.saturating_add(self.next_text(e)?);
                }
                Ok(dropped)
            }
            TextPacket::BossEvent => {
                e.bytes(UUID_BYTES)?;
                match e.read::<VarInt>()?.value().0 {
                    BOSS_ADD | BOSS_UPDATE_NAME => self.next_text(e),
                    _ => Ok(0),
                }
            }
            TextPacket::Objective => {
                e.read::<&[u8]>()?;
                let method = *e.read::<u8>()?.value();
                if method != OBJECTIVE_ADD && method != OBJECTIVE_CHANGE {
                    return Ok(0);
                }
                let name = self.next_text(e)?;
                e.read::<VarInt>()?;
                Ok(name.saturating_add(self.number_format(e)?))
            }
            TextPacket::Score => {
                e.read::<&[u8]>()?;
                e.read::<&[u8]>()?;
                e.read::<VarInt>()?;
                let name = self.optional_text(e)?;
                Ok(name.saturating_add(self.number_format(e)?))
            }
            TextPacket::ResourcePackPush => {
                e.bytes(UUID_BYTES)?;
                e.read::<&[u8]>()?;
                e.read::<&[u8]>()?;
                e.bytes(1)?;
                self.optional_text(e)
            }
            TextPacket::PlayerChat(mask) => self.player_chat(e, |e| filter(e, mask)),
            TextPacket::PlayerInfoUpdate => self.player_info(e),
            TextPacket::CommandSuggestions => {
                for _ in 0..3 {
                    e.read::<VarInt>()?;
                }
                let mut dropped = 0u64;
                for _ in 0..e.read::<VarInt>()?.value().0 {
                    e.read::<&[u8]>()?;
                    dropped = dropped.saturating_add(self.optional_text(e)?);
                }
                Ok(dropped)
            }
            TextPacket::ServerLinks => {
                let mut dropped = 0u64;
                for _ in 0..e.read::<VarInt>()?.value().0 {
                    if *e.read::<u8>()?.value() == 0 {
                        dropped = dropped.saturating_add(self.next_text(e)?);
                    } else {
                        e.read::<VarInt>()?;
                    }
                    e.read::<&[u8]>()?;
                }
                Ok(dropped)
            }
            TextPacket::MapItemData => self.map_item_data(e, |e| e.read::<VarInt>().map(drop)),
            TextPacket::Dialog => self.dialog_nbt(e),
            TextPacket::JsonText => self.json_text(e),
            TextPacket::DialogHolder => {
                if e.read::<VarInt>()?.value().0 != 0 {
                    return Ok(0);
                }
                self.dialog_nbt(e)
            }
        }
    }

    fn next_text(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let text = e.read::<WireNbt>()?;
        self.text(e, &text)
    }

    pub(crate) fn dialog_nbt(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let dialog = e.read::<WireNbt>()?;
        let mapped = self.map_nbt(dialog.bytes(), |hovers, tag, mapped| {
            if let NbtTag::Compound(dialog) = tag {
                hovers.dialog(dialog, mapped);
            }
        })?;
        let Some(mapped) = mapped else {
            return Ok(0);
        };
        e.replace(&dialog, &mapped.tag)?;
        Ok(mapped.dropped)
    }

    fn number_format(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        if *e.read::<u8>()?.value() == 0 {
            return Ok(0);
        }
        match e.read::<VarInt>()?.value().0 {
            NUMBER_BLANK => Ok(0),
            NUMBER_STYLED | NUMBER_FIXED => self.next_text(e),
            _ => Err(MALFORMED),
        }
    }

    pub(crate) fn json_text(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let field = e.read::<&[u8]>()?;
        let json = core::str::from_utf8(field.value()).map_err(|_| MALFORMED)?;
        let text: Text<ItemHover> = json.parse().map_err(|_| MALFORMED)?;
        let mut tag = to_nbt_tag(&text).map_err(|_| TranslateError::Internal)?;
        let mut mapped = Mapped::default();
        self.walk(&mut tag, &mut mapped);
        if !mapped.changed {
            return Ok(0);
        }
        let json = from_tag::<Text<ItemHover>>(tag)
            .map_err(|_| TranslateError::Internal)?
            .to_string();
        e.replace(&field, &json.as_bytes())?;
        Ok(mapped.dropped)
    }

    pub fn map_item_data<'a>(
        &self,
        e: &mut Editor<'a, '_>,
        mut decoration: impl FnMut(&mut Editor<'a, '_>) -> Result<(), TranslateError>,
    ) -> Result<u64, TranslateError> {
        e.read::<VarInt>()?;
        e.bytes(2)?;
        let mut dropped = 0u64;
        if *e.read::<u8>()?.value() != 0 {
            for _ in 0..e.read::<VarInt>()?.value().0 {
                decoration(e)?;
                e.bytes(3)?;
                dropped = dropped.saturating_add(self.optional_text(e)?);
            }
        }
        Ok(dropped)
    }

    fn player_info(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let actions = *e.read::<u8>()?.value();
        let mut dropped = 0u64;
        for _ in 0..e.read::<VarInt>()?.value().0 {
            e.bytes(UUID_BYTES)?;
            if actions & ADD_PLAYER != 0 {
                e.read::<&[u8]>()?;
                for _ in 0..e.read::<VarInt>()?.value().0 {
                    e.read::<&[u8]>()?;
                    e.read::<&[u8]>()?;
                    if *e.read::<u8>()?.value() != 0 {
                        e.read::<&[u8]>()?;
                    }
                }
            }
            if actions & INITIALIZE_CHAT != 0 && *e.read::<u8>()?.value() != 0 {
                e.bytes(UUID_BYTES)?;
                e.bytes(size_of::<i64>())?;
                for _ in 0..2 {
                    let len = *e.length()?.value();
                    e.bytes(len)?;
                }
            }
            if actions & UPDATE_GAME_MODE != 0 {
                e.read::<VarInt>()?;
            }
            if actions & UPDATE_LISTED != 0 {
                e.bytes(1)?;
            }
            if actions & UPDATE_LATENCY != 0 {
                e.read::<VarInt>()?;
            }
            if actions & UPDATE_DISPLAY_NAME != 0 {
                dropped = dropped.saturating_add(self.optional_text(e)?);
            }
            if actions & UPDATE_LIST_ORDER != 0 {
                e.read::<VarInt>()?;
            }
            if actions & UPDATE_HAT != 0 {
                e.bytes(1)?;
            }
        }
        Ok(dropped)
    }

    pub fn player_chat<'a>(
        &self,
        e: &mut Editor<'a, '_>,
        filter: impl FnOnce(&mut Editor<'a, '_>) -> Result<(), TranslateError>,
    ) -> Result<u64, TranslateError> {
        e.read::<VarInt>()?;
        e.bytes(16)?;
        e.read::<VarInt>()?;
        if *e.read::<u8>()?.value() != 0 {
            e.bytes(SIGNATURE_BYTES)?;
        }
        e.read::<&[u8]>()?;
        e.bytes(16)?;
        for _ in 0..e.read::<VarInt>()?.value().0 {
            if e.read::<VarInt>()?.value().0 == 0 {
                e.bytes(SIGNATURE_BYTES)?;
            }
        }
        let unsigned = self.optional_text(e)?;
        if e.read::<VarInt>()?.value().0 == FILTER_PARTIAL {
            filter(e)?;
        }
        Ok(unsigned.saturating_add(self.chat_names(e)?))
    }

    fn chat_names(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let mut dropped = 0u64;
        if e.read::<VarInt>()?.value().0 == 0 {
            for _ in 0..CHAT_DECORATIONS {
                e.read::<&[u8]>()?;
                for _ in 0..e.read::<VarInt>()?.value().0 {
                    e.read::<VarInt>()?;
                }
                dropped = dropped.saturating_add(self.next_text(e)?);
            }
        }
        Ok(dropped
            .saturating_add(self.next_text(e)?)
            .saturating_add(self.optional_text(e)?))
    }

    fn walk(&self, tag: &mut NbtTag, mapped: &mut Mapped) {
        match tag {
            NbtTag::List(texts) => texts.iter_mut().for_each(|text| self.walk(text, mapped)),
            NbtTag::Compound(text) => {
                if self.objects == ObjectContent::Literal && literal_object(text) {
                    mapped.changed = true;
                    mapped.dropped = mapped.dropped.saturating_add(1);
                }
                let mut removed = false;
                for (name, child) in &mut text.child_tags {
                    match (name.as_str(), child) {
                        (EXTRA | WITH | SEPARATOR, child) => self.walk(child, mapped),
                        (HOVER_EVENT, NbtTag::Compound(hover)) => {
                            removed |= self.hover(hover, mapped) == HoverItem::Removed;
                        }
                        (CLICK_EVENT, NbtTag::Compound(click)) => self.click(click, ACTION, mapped),
                        (ATLAS, NbtTag::String(atlas)) => self.atlas(atlas, mapped),
                        _ => {}
                    }
                }
                if removed {
                    text.child_tags.retain(|(name, _)| name != HOVER_EVENT);
                    mapped.changed = true;
                    mapped.dropped = mapped.dropped.saturating_add(1);
                }
            }
            _ => {}
        }
    }

    fn atlas(&self, atlas: &mut String, mapped: &mut Mapped) {
        let Some(row) = self
            .atlases
            .iter()
            .find(|row| bare(row.atlas) == bare(atlas))
        else {
            return;
        };
        *atlas = row.substitute.to_string();
        mapped.changed = true;
    }

    fn marks_rewrite(&self, string: WireString<'_>) -> bool {
        match string {
            WireString::Key(key) if key == ATLAS.as_bytes() => !self.atlases.is_empty(),
            WireString::Key(key) if OBJECT_KEYS.iter().any(|object| key == object.as_bytes()) => {
                self.objects == ObjectContent::Literal
            }
            string => marks_rewrite(string),
        }
    }

    fn hover(&self, hover: &mut NbtCompound, mapped: &mut Mapped) -> HoverItem {
        let action = match hover.get_string(ACTION) {
            Some(SHOW_ITEM) => Action::Item,
            Some(SHOW_ENTITY) => Action::Entity,
            Some(SHOW_TEXT) => Action::Text,
            _ => return HoverItem::Kept(0),
        };
        if action == Action::Item {
            return self.item(hover, mapped);
        }
        if action == Action::Entity && !(self.uuid)(hover.get(UUID)) {
            return HoverItem::Removed;
        }
        for (name, child) in &mut hover.child_tags {
            match (action, name.as_str(), child) {
                (Action::Entity, ID, NbtTag::String(key)) => self.key(ENTITY_TYPE, key, mapped),
                (Action::Entity, NAME, text) | (Action::Text, VALUE, text) => {
                    self.walk(text, mapped);
                }
                _ => {}
            }
        }
        HoverItem::Kept(0)
    }

    fn item(&self, item: &mut NbtCompound, mapped: &mut Mapped) -> HoverItem {
        let listed = matches!(item.get(COMPONENTS), Some(NbtTag::Compound(components)) if !components.is_empty());
        let kept = (self.item)(self, item);
        let HoverItem::Kept(dropped) = kept else {
            return kept;
        };
        if listed {
            mapped.changed = true;
            mapped.dropped = mapped.dropped.saturating_add(dropped);
        }
        for (name, child) in &mut item.child_tags {
            if let (ID, NbtTag::String(key)) = (name.as_str(), child) {
                self.key(ITEM, key, mapped);
            }
        }
        kept
    }

    fn click(&self, event: &mut NbtCompound, field: &str, mapped: &mut Mapped) {
        if event.get_string(field).map(bare) != Some(SHOW_DIALOG) {
            return;
        }
        for (name, child) in &mut event.child_tags {
            if let (DIALOG, NbtTag::Compound(dialog)) = (name.as_str(), child) {
                self.dialog(dialog, mapped);
            }
        }
    }

    fn dialog(&self, dialog: &mut NbtCompound, mapped: &mut Mapped) {
        for (name, child) in &mut dialog.child_tags {
            match name.as_str() {
                TITLE | EXTERNAL_TITLE => self.walk(child, mapped),
                BODY => each(child, |element| self.element(element, mapped)),
                INPUTS => each(child, |input| self.input(input, mapped)),
                ACTION | YES | NO | EXIT_ACTION | ACTIONS => {
                    each(child, |button| self.button(button, mapped));
                }
                DIALOGS => each(child, |inline| self.dialog(inline, mapped)),
                _ => {}
            }
        }
    }

    fn element(&self, element: &mut NbtCompound, mapped: &mut Mapped) {
        for (name, child) in &mut element.child_tags {
            match (name.as_str(), child) {
                (CONTENTS, text) => self.walk(text, mapped),
                (ITEM_FIELD, NbtTag::Compound(item)) => {
                    self.item(item, mapped);
                }
                (DESCRIPTION, NbtTag::Compound(message)) if message.get(CONTENTS).is_some() => {
                    self.element(message, mapped);
                }
                (DESCRIPTION, text) => self.walk(text, mapped),
                _ => {}
            }
        }
    }

    fn input(&self, input: &mut NbtCompound, mapped: &mut Mapped) {
        for (name, child) in &mut input.child_tags {
            match name.as_str() {
                LABEL => self.walk(child, mapped),
                OPTIONS => each(child, |option| {
                    for (name, display) in &mut option.child_tags {
                        if name == DISPLAY {
                            self.walk(display, mapped);
                        }
                    }
                }),
                _ => {}
            }
        }
    }

    fn button(&self, button: &mut NbtCompound, mapped: &mut Mapped) {
        for (name, child) in &mut button.child_tags {
            match (name.as_str(), child) {
                (LABEL | TOOLTIP, text) => self.walk(text, mapped),
                (ACTION, NbtTag::Compound(action)) => self.click(action, TYPE, mapped),
                _ => {}
            }
        }
    }

    fn key(&self, registry: &str, key: &mut String, mapped: &mut Mapped) {
        if let Some(row) = KeySubstitute::rows(self.keys, key)
            .iter()
            .find(|row| row.registry == registry)
        {
            *key = row.substitute.to_string();
            mapped.changed = true;
        }
    }
}

fn filter(e: &mut Editor<'_, '_>, mask: FilterMask) -> Result<(), TranslateError> {
    let len = *e.length()?.value();
    let bytes = match mask {
        FilterMask::Bytes => len,
        FilterMask::Words => len.saturating_mul(FILTER_WORD),
    };
    e.bytes(bytes).map(drop)
}

fn each(tag: &mut NbtTag, mut visit: impl FnMut(&mut NbtCompound)) {
    match tag {
        NbtTag::Compound(compound) => visit(compound),
        NbtTag::List(list) => {
            for element in list {
                if let NbtTag::Compound(compound) = element {
                    visit(compound);
                }
            }
        }
        _ => {}
    }
}

fn bare(key: &str) -> &str {
    key.strip_prefix(NAMESPACE).unwrap_or(key)
}

fn marks_rewrite(string: WireString<'_>) -> bool {
    match string {
        WireString::Key(key) => key == HOVER_EVENT.as_bytes(),
        WireString::Value(value) => {
            value.strip_prefix(NAMESPACE.as_bytes()).unwrap_or(value) == SHOW_DIALOG.as_bytes()
        }
    }
}

const OBJECT: &str = "object";
const TEXT: &str = "text";
const SPRITE: &str = "sprite";
const PLAYER: &str = "player";
pub(crate) const OBJECT_KEYS: [&str; 3] = [OBJECT, SPRITE, PLAYER];
const OTHER_CONTENTS: [&str; 6] = [TEXT, "translate", "score", "selector", "keybind", "nbt"];
const OBJECT_FIELDS: [&str; 6] = [TYPE, OBJECT, SPRITE, "atlas", PLAYER, "hat"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ObjectContent {
    Keep,
    Literal,
}

pub fn literal_object(text: &mut NbtCompound) -> bool {
    let has = |key: &str| text.child_tags.iter().any(|(name, _)| name == key);
    let object = match text.get_string(TYPE) {
        Some(kind) => kind == OBJECT,
        None => {
            OBJECT_KEYS.iter().any(|key| has(key)) && !OTHER_CONTENTS.iter().any(|key| has(key))
        }
    };
    if !object {
        return false;
    }
    let label = match (text.get_string(SPRITE), text.get(PLAYER)) {
        (Some(sprite), _) => String::from(sprite),
        (None, Some(NbtTag::String(name))) => name.clone(),
        (None, Some(NbtTag::Compound(profile))) => {
            String::from(profile.get_string(NAME).unwrap_or_default())
        }
        _ => String::new(),
    };
    text.child_tags
        .retain(|(name, _)| !OBJECT_FIELDS.contains(&name.as_str()));
    text.put_string(TEXT, format!("[{label}]"));
    true
}

pub struct Nested {
    pub degraded: u64,
    pub direct: Option<NbtTag>,
}

impl From<u64> for Nested {
    fn from(degraded: u64) -> Self {
        Self {
            degraded,
            direct: None,
        }
    }
}

impl Nested {
    #[must_use]
    pub fn sound(key: &mut String, degraded: u64) -> Self {
        Self {
            degraded,
            direct: Some(direct_sound(core::mem::take(key))),
        }
    }
}

#[must_use]
pub fn same_key(known: &str, key: &str) -> bool {
    known.strip_prefix(NAMESPACE).unwrap_or(known) == key.strip_prefix(NAMESPACE).unwrap_or(key)
}

pub fn substitute_key(table: &[KeySubstitute], key: &mut String) {
    if let Some(row) = KeySubstitute::rows(table, key).first() {
        *key = row.substitute.to_string();
    }
}

#[must_use]
pub fn source_only_sound(sounds: &[&str], key: &str) -> bool {
    sounds.binary_search(&key).is_ok()
}
