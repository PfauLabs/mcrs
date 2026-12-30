use bevy_app::{App, Last, MainScheduleOrder, Plugin};
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::run_once;
use bevy_ecs::system::ResMut;
use bevy_state::state::OnEnter;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_channel::{
    DimClosed, DimDelivered, DimOpened, JoinPrepared, RoutedInput,
};
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_dimensions::DimensionOrders;
use mcrs_minecraft_engine_player_flow::PlayerPersistencePlugin;
use mcrs_minecraft_engine_shared::WallClockStart;

use crate::dim::DimSubAppHandle;
use crate::dim_cells::{ClosingDimensions, DimCells, tick_dimensions};
use crate::dim_opening::StartFailures;
use crate::dim_tick::{TickDimensions, TickDimensionsSet};
use crate::dimension_orders::{
    DeletedFolder, Orders, advance_orders, call_start_orders, deleted_folder_empties,
    deleted_folder_waits, empty_deleted_folder, finish_deleted_folder, orders_can_start,
    orders_go_on, orders_run, start_orders,
};
use crate::folder_claims::FolderClaims;
use crate::roster::PlayerRoster;
use crate::start_list::StartListWriter;

pub struct DimCellsPlugin;

impl Plugin for DimCellsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PlayerPersistencePlugin);
        app.init_resource::<DimCells>();
        app.init_resource::<PlayerRoster>();
        app.init_resource::<RunningDimensions>();
        app.init_resource::<DimensionOrders>();
        app.init_resource::<Orders>();
        app.init_resource::<FolderClaims>();
        app.init_resource::<DeletedFolder>();
        app.init_resource::<StartListWriter>();
        app.init_resource::<StartFailures>();
        app.init_resource::<ClosingDimensions>();
        app.add_observer(
            |removed: On<Remove<DimSubAppHandle>>, mut closing: ResMut<ClosingDimensions>| {
                closing.0.push(removed.event().entity);
            },
        );
        app.add_systems(
            OnEnter(AppState::Playing),
            call_start_orders.run_if(run_once),
        );
        app.add_systems(
            Last,
            (
                empty_deleted_folder.run_if(deleted_folder_waits),
                finish_deleted_folder.run_if(deleted_folder_empties),
                advance_orders.run_if(orders_run),
                start_orders.run_if(orders_can_start),
            )
                .chain()
                .run_if(orders_go_on),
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
}
