use std::net::SocketAddr;

use bevy_app::{App, AppExit, Last, Plugin};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy_ecs::system::{Local, Res, ResMut};
use mcrs_metrics::Page;
use tokio::sync::watch;

use crate::endpoint;

const UPDATES_PER_SNAPSHOT: u32 = 20;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CollectMetrics;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SnapshotSet;

#[derive(Resource)]
struct Snapshots(watch::Sender<String>);

pub struct MetricsExporterPlugin {
    pub address: SocketAddr,
}

impl Plugin for MetricsExporterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Page>();
        app.configure_sets(Last, SnapshotSet.run_if(snapshot_due));
        app.configure_sets(Last, CollectMetrics.in_set(SnapshotSet));
        app.add_systems(
            Last,
            publish_snapshot
                .run_if(resource_exists::<Snapshots>)
                .in_set(SnapshotSet)
                .after(CollectMetrics),
        );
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

fn publish_snapshot(snapshots: Res<Snapshots>, mut page: ResMut<Page>) {
    snapshots.0.send_modify(|text| page.finish_into(text));
}
