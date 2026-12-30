use mcrs_minecraft_engine_tab_list::{TabLook, TabSkin};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_tab_list::{SkinId, TextId};
use mcrs_minecraft_text::{IntoText, RawText, Text};
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct NameId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct NameKey {
    child: Option<NameId>,
    player: Option<NameId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Frame {
    pub(crate) header: Option<TextId>,
    pub(crate) footer: Option<TextId>,
}

impl Frame {
    pub(crate) fn or(self, other: Self) -> Self {
        Self {
            header: self.header.or(other.header),
            footer: self.footer.or(other.footer),
        }
    }
}

#[derive(Debug)]
pub(crate) struct HeldLook {
    name: NameId,
    parts: Option<Box<TabLook>>,
    skin: Option<SkinId>,
    frame: Frame,
}

impl HeldLook {
    pub(crate) fn order(&self) -> Option<i32> {
        self.parts.as_ref()?.order.map(|order| order.0)
    }

    pub(crate) fn ping(&self) -> Option<i32> {
        self.parts.as_ref()?.ping.map(|ping| ping.0)
    }

    pub(crate) fn skin(&self) -> Option<SkinId> {
        self.skin
    }

    pub(crate) fn game_mode(&self) -> Option<GameMode> {
        self.parts.as_ref()?.game_mode.map(|game_mode| game_mode.0)
    }

    pub(crate) fn frame(&self) -> Frame {
        self.frame
    }

    fn prefix(&self) -> Option<&Text> {
        let parts = self.parts.as_ref()?;
        parts.prefix.as_ref().map(|prefix| &prefix.0)
    }

    pub(crate) fn name(&self) -> Option<&Text> {
        let parts = self.parts.as_ref()?;
        parts.name.as_ref().map(|name| &name.0)
    }
}

#[derive(Debug, Default)]
pub(crate) struct TabTexts {
    texts: FxHashMap<TextId, RawText<'static>>,
    scratch: Vec<u8>,
    skins: FxHashMap<SkinId, ProfileProperties>,
    names: FxHashMap<NameKey, Option<TextId>>,
    ended: FxHashSet<NameId>,
    last: u64,
}

impl TabTexts {
    pub(crate) fn get(&self, id: TextId) -> Option<&RawText<'static>> {
        self.texts.get(&id)
    }

    pub(crate) fn skin(&self, id: SkinId) -> Option<&ProfileProperties> {
        self.skins.get(&id)
    }

    pub(crate) fn hold<L: NameIds + IdNames>(&mut self, parts: &TabLook, names: &L) -> HeldLook {
        let mut look = HeldLook {
            name: NameId(self.next()),
            parts: None,
            skin: None,
            frame: Frame::default(),
        };
        self.replace(&mut look, parts, names);
        look
    }

    pub(crate) fn replace<L: NameIds + IdNames>(
        &mut self,
        look: &mut HeldLook,
        parts: &TabLook,
        names: &L,
    ) -> bool {
        let default = TabLook::default();
        let held = look.parts.as_deref().unwrap_or(&default);
        if held == parts {
            return false;
        }
        let renamed = held.prefix != parts.prefix || held.name != parts.name;
        let reskinned = held.skin != parts.skin;
        let restyled = held.order != parts.order
            || held.ping != parts.ping
            || held.game_mode != parts.game_mode;
        if held.header != parts.header {
            self.remove(look.frame.header);
            look.frame.header = parts
                .header
                .as_ref()
                .and_then(|header| self.add(&header.0, names));
        }
        if held.footer != parts.footer {
            self.remove(look.frame.footer);
            look.frame.footer = parts
                .footer
                .as_ref()
                .and_then(|footer| self.add(&footer.0, names));
        }
        if reskinned {
            self.remove_skin(look.skin);
            look.skin = parts.skin.as_ref().map(|skin| self.add_skin(skin));
        }
        if *parts == default {
            look.parts = None;
        } else {
            **look.parts.get_or_insert_default() = parts.clone();
        }
        if renamed {
            self.rename(look);
        }
        renamed || reskinned || restyled
    }

    pub(crate) fn rename(&mut self, look: &mut HeldLook) {
        self.end(look.name);
        look.name = NameId(self.next());
    }

    pub(crate) fn release(&mut self, look: &HeldLook) {
        self.end(look.name);
        self.remove(look.frame.header);
        self.remove(look.frame.footer);
        self.remove_skin(look.skin);
    }

    fn end(&mut self, name: NameId) {
        self.ended.insert(name);
        if self.ended.len() > self.names.len() {
            self.sweep();
        }
    }

    pub(crate) fn sweep(&mut self) {
        if self.ended.is_empty() {
            return;
        }
        let Self {
            texts,
            names,
            ended,
            ..
        } = self;
        names.retain(|key, text| {
            let lives = [key.child, key.player]
                .iter()
                .flatten()
                .all(|name| !ended.contains(name));
            if !lives && let Some(text) = text {
                texts.remove(text);
            }
            lives
        });
        ended.clear();
    }

    pub(crate) fn text_name<L: NameIds + IdNames>(
        &mut self,
        child: &HeldLook,
        text: &Text,
        names: &L,
    ) -> Option<TextId> {
        let key = NameKey {
            child: Some(child.name),
            player: None,
        };
        self.name(key, child.prefix(), child.name().unwrap_or(text), names)
    }

    pub(crate) fn player_name<L: NameIds + IdNames>(
        &mut self,
        child: Option<&HeldLook>,
        player: &HeldLook,
        username: &RawText<'static>,
        names: &L,
    ) -> Option<TextId> {
        let child_prefix = child.and_then(HeldLook::prefix);
        let child_name = child.and_then(HeldLook::name);
        let prefix = child_prefix.or_else(|| player.prefix());
        let name = child_name.or_else(|| player.name());
        if prefix.is_none() && name.is_none() {
            return None;
        }
        let names_child = child_prefix.is_some() || child_name.is_some();
        let names_player = child_prefix.is_none() || child_name.is_none();
        let key = NameKey {
            child: child.filter(|_| names_child).map(|child| child.name),
            player: names_player.then_some(player.name),
        };
        if let Some(held) = self.names.get(&key) {
            return *held;
        }
        if let Some(name) = name {
            return self.name(key, prefix, name, names);
        }
        let username = username
            .to_text()
            .inspect_err(|error| {
                tracing::warn!("a tab list name did not decode: {error:#}");
            })
            .ok()?;
        self.name(key, prefix, &username, names)
    }

    fn name<L: NameIds + IdNames>(
        &mut self,
        key: NameKey,
        prefix: Option<&Text>,
        name: &Text,
        names: &L,
    ) -> Option<TextId> {
        if let Some(held) = self.names.get(&key) {
            return *held;
        }
        let id = match prefix {
            None => self.add(name, names),
            Some(prefix) => {
                let joined = Text::text("")
                    .add_child(prefix.clone())
                    .add_child(name.clone());
                self.add(&joined, names)
            }
        };
        self.names.insert(key, id);
        id
    }

    fn add<L: NameIds + IdNames>(&mut self, text: &Text, names: &L) -> Option<TextId> {
        let raw = encoded(text, names, &mut self.scratch)?;
        let id = TextId(self.next());
        self.texts.insert(id, raw);
        Some(id)
    }

    fn remove(&mut self, id: Option<TextId>) {
        if let Some(id) = id {
            self.texts.remove(&id);
        }
    }

    fn add_skin(&mut self, skin: &TabSkin) -> SkinId {
        let id = SkinId(self.next());
        self.skins.insert(id, skin.0.clone());
        id
    }

    fn remove_skin(&mut self, id: Option<SkinId>) {
        if let Some(id) = id {
            self.skins.remove(&id);
        }
    }

    fn next(&mut self) -> u64 {
        self.last = self.last.wrapping_add(1);
        self.last
    }
}

pub(crate) fn encoded<L: NameIds + IdNames>(
    text: &Text,
    names: &L,
    scratch: &mut Vec<u8>,
) -> Option<RawText<'static>> {
    write_text(text, names, scratch)
        .map(RawText::into_owned)
        .inspect_err(|error| tracing::warn!("a tab list text did not encode: {error:#}"))
        .ok()
}
