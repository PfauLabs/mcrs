use mcrs_minecraft_core::VERSION;

use crate::Packet;
use crate::configuration::ClientboundFinishConfiguration;
use crate::game::ClientboundStartConfiguration;

pub const PROTOCOL_1_21_4: i32 = 769;
pub const PROTOCOL_1_21_5: i32 = 770;
pub const PROTOCOL_1_21_6: i32 = 771;
pub const PROTOCOL_1_21_7: i32 = 772;
pub const PROTOCOL_1_21_9: i32 = 773;
pub const PROTOCOL_1_21_11: i32 = 774;
pub const PROTOCOL_26_1: i32 = 775;
pub const PROTOCOL_26_2: i32 = 776;
pub const PROTOCOL_26_3: i32 = 777;

mod releases {
    include!("../generated/endpoint_releases.rs");
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum SwitchMode {
    Immediate,
    Acknowledged,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum KeyForm {
    Rsa,
    X25519,
}

#[derive(Debug, PartialEq, Eq)]
pub struct EndpointProfile {
    protocol: i32,
    first_release: &'static str,
    last_release: &'static str,
    switch_mode: SwitchMode,
    key_form: KeyForm,
    finish_configuration: i32,
    start_configuration: i32,
}

static ROWS: [EndpointProfile; 10] = [
    EndpointProfile {
        protocol: PROTOCOL_1_21_4,
        first_release: releases::V769_FIRST,
        last_release: releases::V769_LAST,
        switch_mode: SwitchMode::Immediate,
        key_form: KeyForm::Rsa,
        finish_configuration: 3,
        start_configuration: 112,
    },
    EndpointProfile {
        protocol: PROTOCOL_1_21_5,
        first_release: releases::V770_FIRST,
        last_release: releases::V770_LAST,
        switch_mode: SwitchMode::Immediate,
        key_form: KeyForm::Rsa,
        finish_configuration: 3,
        start_configuration: 111,
    },
    EndpointProfile {
        protocol: PROTOCOL_1_21_6,
        first_release: releases::V771_FIRST,
        last_release: releases::V771_LAST,
        switch_mode: SwitchMode::Immediate,
        key_form: KeyForm::Rsa,
        finish_configuration: 3,
        start_configuration: 111,
    },
    EndpointProfile {
        protocol: PROTOCOL_1_21_7,
        first_release: releases::V772_FIRST,
        last_release: releases::V772_LAST,
        switch_mode: SwitchMode::Immediate,
        key_form: KeyForm::Rsa,
        finish_configuration: 3,
        start_configuration: 111,
    },
    EndpointProfile {
        protocol: PROTOCOL_1_21_9,
        first_release: releases::V773_FIRST,
        last_release: releases::V773_LAST,
        switch_mode: SwitchMode::Immediate,
        key_form: KeyForm::Rsa,
        finish_configuration: 3,
        start_configuration: 116,
    },
    EndpointProfile {
        protocol: PROTOCOL_1_21_11,
        first_release: releases::V774_FIRST,
        last_release: releases::V774_LAST,
        switch_mode: SwitchMode::Immediate,
        key_form: KeyForm::Rsa,
        finish_configuration: 3,
        start_configuration: 116,
    },
    EndpointProfile {
        protocol: PROTOCOL_26_1,
        first_release: releases::V775_FIRST,
        last_release: releases::V775_LAST,
        switch_mode: SwitchMode::Immediate,
        key_form: KeyForm::Rsa,
        finish_configuration: 3,
        start_configuration: 118,
    },
    EndpointProfile {
        protocol: PROTOCOL_26_2,
        first_release: releases::V776_FIRST,
        last_release: releases::V776_LAST,
        switch_mode: SwitchMode::Immediate,
        key_form: KeyForm::Rsa,
        finish_configuration: 3,
        start_configuration: 118,
    },
    EndpointProfile {
        protocol: PROTOCOL_26_3,
        first_release: releases::V777_FIRST,
        last_release: releases::V777_LAST,
        switch_mode: SwitchMode::Immediate,
        key_form: KeyForm::Rsa,
        finish_configuration: 3,
        start_configuration: 120,
    },
    EndpointProfile {
        protocol: VERSION.protocol_version,
        first_release: releases::NATIVE_FIRST,
        last_release: releases::NATIVE_LAST,
        switch_mode: SwitchMode::Acknowledged,
        key_form: KeyForm::X25519,
        finish_configuration: ClientboundFinishConfiguration::ID,
        start_configuration: ClientboundStartConfiguration::ID,
    },
];

impl EndpointProfile {
    pub const NATIVE: &'static Self = &ROWS[9];

    #[must_use]
    pub fn of(protocol: i32) -> Option<&'static Self> {
        ROWS.iter().find(|row| row.protocol == protocol)
    }

    #[must_use]
    pub fn rows() -> &'static [Self] {
        &ROWS
    }

    #[must_use]
    pub const fn protocol(&self) -> i32 {
        self.protocol
    }

    #[must_use]
    pub const fn first_release(&self) -> &'static str {
        self.first_release
    }

    #[must_use]
    pub const fn last_release(&self) -> &'static str {
        self.last_release
    }

    #[must_use]
    pub const fn finish_configuration(&self) -> i32 {
        self.finish_configuration
    }

    #[must_use]
    pub const fn start_configuration(&self) -> i32 {
        self.start_configuration
    }

    #[must_use]
    pub const fn switch_mode(&self) -> SwitchMode {
        self.switch_mode
    }

    #[must_use]
    pub const fn key_form(&self) -> KeyForm {
        self.key_form
    }
}
