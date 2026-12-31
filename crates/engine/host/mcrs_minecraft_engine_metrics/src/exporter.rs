use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bevy_app::{App, Last, Plugin};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition, SystemSet};
use bevy_ecs::system::{Local, Res, ResMut};
use mcrs_metrics::Page;
use tokio::sync::watch;

use crate::endpoint::{self, Snapshot};

const SNAPSHOT_PERIOD: Duration = Duration::from_secs(1);

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CollectMetrics;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SnapshotSet;

#[derive(Resource)]
struct Snapshots(watch::Sender<Snapshot>);

pub struct MetricsExporterPlugin {
    pub address: SocketAddr,
}

struct PagePlugin;

impl Plugin for PagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Page>();
        app.configure_sets(
            Last,
            SnapshotSet.run_if(resource_exists::<Snapshots>.and_then(snapshot_due)),
        );
        app.configure_sets(Last, CollectMetrics.in_set(SnapshotSet));
    }
}

pub(crate) fn add_page(app: &mut App) {
    if !app.is_plugin_added::<PagePlugin>() {
        app.add_plugins(PagePlugin);
    }
}

impl Plugin for MetricsExporterPlugin {
    fn build(&self, app: &mut App) {
        add_page(app);
        app.add_systems(
            Last,
            publish_snapshot.in_set(SnapshotSet).after(CollectMetrics),
        );
    }

    fn finish(&self, app: &mut App) {
        let (snapshots, published) = watch::channel(Snapshot {
            text: String::new(),
            taken: Instant::now(),
        });
        match endpoint::start(self.address, published) {
            Ok(address) => {
                tracing::info!("metrics are at http://{address}/metrics");
                app.insert_resource(Snapshots(snapshots));
            }
            Err(error) => {
                tracing::error!(
                    "the metrics endpoint {} did not start, the server runs without metrics: {error}",
                    self.address
                );
            }
        }
    }
}

fn snapshot_due(mut taken: Local<Option<Instant>>) -> bool {
    let due = taken.is_none_or(|taken| taken.elapsed() >= SNAPSHOT_PERIOD);
    if due {
        *taken = Some(Instant::now());
    }
    due
}

fn publish_snapshot(snapshots: Res<Snapshots>, mut page: ResMut<Page>) {
    snapshots.0.send_modify(|snapshot| {
        page.finish_into(&mut snapshot.text);
        snapshot.taken = Instant::now();
    });
}
