use bevy_app::{App, FixedUpdate, Last, Plugin};
use bevy_ecs::prelude::{
    IntoScheduleConfigs, Res, ResMut, Resource, resource_changed, resource_exists_and_changed,
};
use mcrs_engine_link::{Link, StageHost};
use mcrs_minecraft_chunk::{BlockLight, SkyLight};
use mcrs_minecraft_engine_column_lifecycle::LoadCentres;
use mcrs_minecraft_engine_columns::{
    ColdLightEdit, ColdStageLandSet, ColumnLight, ColumnProduction, LitSection,
};
use mcrs_minecraft_light_engine::world::{Edit, LightWorld};

use crate::light_budget::LightBudget;
use crate::light_link::LightLink;
use crate::light_stage::LightStage;
use crate::light_stage_io::{LightInput, LightOutput};

pub(crate) struct ColdLightPlugin;

#[derive(Resource)]
pub struct ColdLightLink(LightLink);

impl ColdLightLink {
    pub(crate) fn open(world: LightWorld, host: StageHost<'_>) -> Self {
        Self(LightLink::new(Link::new(
            LightStage::awaited_only(world),
            host,
        )))
    }

    pub async fn answered(&mut self) {
        self.0.answered().await;
    }
}

impl Plugin for ColdLightPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            land_cold_light
                .run_if(cold_light_answered)
                .in_set(ColdStageLandSet),
        )
        .add_systems(
            Last,
            (
                send_cold_budget.run_if(resource_changed::<LightBudget>),
                send_cold_centres.run_if(resource_exists_and_changed::<LoadCentres>),
                send_cold_light.run_if(cold_light_due),
            )
                .chain(),
        );
    }
}

fn send_cold_budget(budget: Res<LightBudget>, mut light: ResMut<ColdLightLink>) {
    light.0.send(LightInput::LightBudget(*budget));
}

fn send_cold_centres(centres: Res<LoadCentres>, mut light: ResMut<ColdLightLink>) {
    light.0.send_centres(&centres);
}

fn cold_light_due(production: Res<ColumnProduction>) -> bool {
    production.has_light_work()
}

fn send_cold_light(mut production: ResMut<ColumnProduction>, mut light: ResMut<ColdLightLink>) {
    let light = &mut light.0;
    for edit in production.take_light_edits() {
        let edit = match edit {
            ColdLightEdit::Load { pos, blocks } => Edit::LoadSection {
                pos,
                entity: 0,
                blocks: blocks.0,
            },
            ColdLightEdit::Unload { pos } => Edit::UnloadSection { pos },
            ColdLightEdit::SetBlock { pos, state } => Edit::SetBlock { pos, block: state },
        };
        light.push(edit);
    }
    light.await_columns(production.take_light_awaits());
    light.send_edits();
}

fn cold_light_answered(light: Res<ColdLightLink>) -> bool {
    light.0.has_replies()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the lit sections of each answered column move into the column production"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
fn land_cold_light(mut production: ResMut<ColumnProduction>, mut light: ResMut<ColdLightLink>) {
    for output in light.0.outputs() {
        let LightOutput::Lit(columns) = output else {
            continue;
        };
        for column in columns {
            production.lit(ColumnLight {
                column: column.column,
                sections: column
                    .sections
                    .into_iter()
                    .map(|section| LitSection {
                        y: section.pos.y,
                        block_light: BlockLight(section.block_light.unwrap_or_default()),
                        sky_light: SkyLight(section.sky_light.unwrap_or_default()),
                    })
                    .collect(),
            });
        }
    }
}
