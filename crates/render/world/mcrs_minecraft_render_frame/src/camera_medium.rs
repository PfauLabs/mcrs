use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_resource::ExtractResource;
use mcrs_minecraft_fog::CameraMedium;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, ExtractResource)]
#[extract_app(RenderApp)]
pub struct ActiveCameraMedium(pub CameraMedium);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraWorldPosition(pub DVec3);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, ExtractResource)]
#[extract_app(RenderApp)]
pub struct UnderwaterOverlayActive(pub bool);
