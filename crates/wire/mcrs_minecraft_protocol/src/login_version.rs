use mcrs_minecraft_core::VERSION;

pub const PROTOCOL_26_3: i32 = 777;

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

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct LoginVersion {
    protocol_version: i32,
    switch_mode: SwitchMode,
    key_form: KeyForm,
}

impl LoginVersion {
    pub const V26_3: Self = Self {
        protocol_version: PROTOCOL_26_3,
        switch_mode: SwitchMode::Immediate,
        key_form: KeyForm::Rsa,
    };

    pub const OWN: Self = Self {
        protocol_version: VERSION.protocol_version,
        switch_mode: SwitchMode::Acknowledged,
        key_form: KeyForm::X25519,
    };

    const ROWS: [Self; 2] = [Self::V26_3, Self::OWN];

    #[must_use]
    pub fn of(protocol_version: i32) -> Option<Self> {
        Self::ROWS
            .into_iter()
            .find(|row| row.protocol_version == protocol_version)
    }

    #[must_use]
    pub const fn protocol_version(self) -> i32 {
        self.protocol_version
    }

    #[must_use]
    pub const fn switch_mode(self) -> SwitchMode {
        self.switch_mode
    }

    #[must_use]
    pub const fn key_form(self) -> KeyForm {
        self.key_form
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_protocol_number_finds_its_row_and_another_number_finds_none() {
        assert_eq!(LoginVersion::of(777), Some(LoginVersion::V26_3));
        assert_eq!(
            LoginVersion::of(VERSION.protocol_version),
            Some(LoginVersion::OWN)
        );
        assert_eq!(LoginVersion::of(VERSION.protocol_version + 1), None);
        assert_eq!(LoginVersion::of(776), None);
    }

    #[test]
    fn each_version_derives_its_switch_mode_and_key_form() {
        assert_eq!(LoginVersion::V26_3.switch_mode(), SwitchMode::Immediate);
        assert_eq!(LoginVersion::V26_3.key_form(), KeyForm::Rsa);
        assert_eq!(LoginVersion::OWN.switch_mode(), SwitchMode::Acknowledged);
        assert_eq!(LoginVersion::OWN.key_form(), KeyForm::X25519);
    }
}
