use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerRotation {
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NpcPose {
    pub position: [f64; 3],
    pub pitch: u8,
    pub yaw: u8,
    pub head_yaw: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NpcValue {
    pub index: u8,
    pub entry: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NpcSlot {
    pub slot: u8,
    pub stack: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Npc {
    pub entity: i32,
    pub uuid: u128,
    pub data: i32,
    pub velocity: [i16; 3],
    pub pose: NpcPose,
    pub properties: Vec<u8>,
    pub spawned: bool,
    pub values: Vec<NpcValue>,
    pub equipment: Vec<NpcSlot>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NpcHold {
    pub entity: i32,
    pub records: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Npcs {
    pub list: Vec<Npc>,
    pub hold: Option<NpcHold>,
    pub bundle_open: bool,
    pub team_sent: bool,
}

impl Npcs {
    #[must_use]
    pub fn get(&self, entity: i32) -> Option<&Npc> {
        self.list.iter().find(|npc| npc.entity == entity)
    }

    #[must_use]
    pub fn get_mut(&mut self, entity: i32) -> Option<&mut Npc> {
        self.list.iter_mut().find(|npc| npc.entity == entity)
    }

    pub fn forget(&mut self, entity: i32) -> Option<Npc> {
        self.list.extract_if(.., |npc| npc.entity == entity).next()
    }

    pub fn end_level(&mut self) -> Vec<u128> {
        let uuids = self.list.drain(..).map(|npc| npc.uuid).collect();
        self.hold = None;
        self.bundle_open = false;
        self.team_sent = false;
        uuids
    }
}
