use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PlayerRotation {
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NpcPose {
    pub(crate) position: [f64; 3],
    pub(crate) pitch: u8,
    pub(crate) yaw: u8,
    pub(crate) head_yaw: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NpcValue {
    pub(crate) index: u8,
    pub(crate) entry: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NpcSlot {
    pub(crate) slot: u8,
    pub(crate) stack: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Npc {
    pub(crate) entity: i32,
    pub(crate) uuid: u128,
    pub(crate) data: i32,
    pub(crate) velocity: [i16; 3],
    pub(crate) pose: NpcPose,
    pub(crate) properties: Vec<u8>,
    pub(crate) spawned: bool,
    pub(crate) values: Vec<NpcValue>,
    pub(crate) equipment: Vec<NpcSlot>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NpcHold {
    pub(crate) entity: i32,
    pub(crate) records: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Npcs {
    pub(crate) list: Vec<Npc>,
    pub(crate) hold: Option<NpcHold>,
    pub(crate) bundle_open: bool,
    pub(crate) team_sent: bool,
}

impl Npcs {
    pub(crate) fn get(&self, entity: i32) -> Option<&Npc> {
        self.list.iter().find(|npc| npc.entity == entity)
    }

    pub(crate) fn get_mut(&mut self, entity: i32) -> Option<&mut Npc> {
        self.list.iter_mut().find(|npc| npc.entity == entity)
    }

    pub(crate) fn forget(&mut self, entity: i32) -> Option<Npc> {
        self.list.extract_if(.., |npc| npc.entity == entity).next()
    }

    pub(crate) fn end_level(&mut self) -> Vec<u128> {
        let uuids = self.list.drain(..).map(|npc| npc.uuid).collect();
        self.hold = None;
        self.bundle_open = false;
        self.team_sent = false;
        uuids
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) player_rotation: PlayerRotation,
    pub(crate) npcs: Npcs,
}

impl State {
    pub fn leave_game(&mut self) {
        self.player_rotation = PlayerRotation::default();
    }
}
