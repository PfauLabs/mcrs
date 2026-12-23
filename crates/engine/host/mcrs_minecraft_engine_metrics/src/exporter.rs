use std::net::SocketAddr;

use bevy_app::{App, AppExit, Last, Plugin};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::{IntoScheduleConfigs, Schedule, ScheduleLabel, SingleThreadedExecutor};
use bevy_ecs::system::Local;
use bevy_ecs::world::{Mut, World};
use mcrs_metrics::Page;
use tokio::sync::watch;

use crate::endpoint;

const UPDATES_PER_SNAPSHOT: u32 = 20;

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CollectMetrics;

#[derive(Resource)]
struct Snapshots(watch::Sender<String>);

pub struct MetricsExporterPlugin {
    pub address: SocketAddr,
}

impl Plugin for MetricsExporterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Page>();
        app.edit_schedule(CollectMetrics, |schedule: &mut Schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
        app.add_systems(Last, collect_metrics.run_if(snapshot_due));
    }

    fn finish(&self, app: &mut App) {
        let (snapshots, published) = watch::channel(String::new());
        match endpoint::start(self.address, published) {
            Ok(address) => {
                tracing::info!("metrics are at http://{address}/metrics");
                app.insert_resource(Snapshots(snapshots));
            }
            Err(error) => {
                tracing::error!(
                    "the metrics endpoint {} did not start: {error}",
                    self.address
                );
                app.world_mut().write_message(AppExit::error());
            }
        }
    }
}

fn snapshot_due(mut updates: Local<u32>) -> bool {
    let due = updates.is_multiple_of(UPDATES_PER_SNAPSHOT);
    *updates = updates.wrapping_add(1);
    due
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "runs the schedule of the collectors, which needs the whole world"
    )
)]
fn collect_metrics(world: &mut World) {
    world.run_schedule(CollectMetrics);
    world.try_resource_scope(|world, mut page: Mut<Page>| {
        if let Some(snapshots) = world.get_resource::<Snapshots>() {
            snapshots.0.send_modify(|text| page.finish_into(text));
        }
    });
}
