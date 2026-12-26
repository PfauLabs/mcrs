use bevy_app::{App, Last, MainScheduleOrder, Plugin};
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_block::{BlockTablesPlugin, DimensionBlockRules};
use mcrs_minecraft_engine_channel::{
    DimClosed, DimDelivered, DimOpened, JoinPrepared, RoutedInput,
};
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_dimensions::DimensionOrders;
use mcrs_minecraft_engine_player_flow::PlayerPersistencePlugin;
use mcrs_minecraft_engine_shared::WallClockStart;

use crate::dim::DimSubAppHandle;
use crate::dim_cells::{ClosingDimensions, DimCells, tick_dimensions};
use crate::dim_opening::{Openings, StartFailures};
use crate::dim_tick::{TickDimensions, TickDimensionsSet};
use crate::dimension_orders::{
    CalledOrders, DeletedFolder, OpenListedDimensions, RunningOrders, advance_orders,
    answer_ended_openings, carry_out_orders, deleted_folder_waits, empty_deleted_folder,
    open_listed_dimensions, openings_ended, orders_run, orders_wait,
};
use crate::folder_claims::FolderClaims;
use crate::roster::PlayerRoster;
use crate::start_list::StartListWriter;

pub struct DimCellsPlugin;

impl Plugin for DimCellsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PlayerPersistencePlugin);
        app.init_resource::<DimCells>();
        app.init_resource::<Openings>();
        app.init_resource::<PlayerRoster>();
        app.init_resource::<RunningDimensions>();
        app.init_resource::<DimensionOrders>();
        app.init_resource::<CalledOrders>();
        app.init_resource::<FolderClaims>();
        app.init_resource::<RunningOrders>();
        app.init_resource::<DeletedFolder>();
        app.init_resource::<StartListWriter>();
        app.init_resource::<StartFailures>();
        app.init_resource::<ClosingDimensions>();
        app.add_observer(
            |removed: On<Remove<DimSubAppHandle>>, mut closing: ResMut<ClosingDimensions>| {
                closing.0.push(removed.event().entity);
            },
        );
        app.add_message::<OpenListedDimensions>();
        app.add_systems(
            Last,
            (
                open_listed_dimensions.run_if(on_message::<OpenListedDimensions>),
                empty_deleted_folder.run_if(deleted_folder_waits),
                answer_ended_openings.run_if(openings_ended),
                advance_orders.run_if(orders_run),
                carry_out_orders.run_if(orders_wait),
            )
                .chain(),
        );
        app.init_resource::<WallClockStart>();
        app.add_message::<DimOpened>();
        app.add_message::<DimClosed>();
        app.add_message::<JoinPrepared>();
        app.add_message::<DimDelivered>();
        app.add_message::<RoutedInput>();
        if let Some(mut order) = app.world_mut().get_resource_mut::<MainScheduleOrder>() {
            order.insert_after(Last, TickDimensions);
        }
        app.configure_sets(
            TickDimensions,
            (TickDimensionsSet::Route, TickDimensionsSet::Tick).chain(),
        );
        app.add_systems(
            TickDimensions,
            tick_dimensions.in_set(TickDimensionsSet::Tick),
        );
    }

    fn cleanup(&self, app: &mut App) {
        if !app.world().contains_resource::<DimensionBlockRules>() {
            let inert = BlockTablesPlugin::INERT;
            inert.build(app);
            inert.finish(app);
        }
    }
}
