use derive_more::Into;
use mcrs_minecraft_wire::{Decode, Encode};

#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode, Into)]
pub struct StatusResponse<'a> {
    pub json: &'a str,
}

#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode, Into)]
pub struct PongResponse {
    pub payload: u64,
}

#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode)]
pub struct StatusRequest;

#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode, Into)]
pub struct PingRequest {
    pub payload: u64,
}
