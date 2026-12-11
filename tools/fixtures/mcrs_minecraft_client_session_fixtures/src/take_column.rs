use anyhow::Context as _;
use bevy::app::App;
use mcrs_minecraft_client_column::Column;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_voxel::ColumnPos;

pub fn take_column(app: &mut App, pos: ColumnPos) -> anyhow::Result<Column> {
    let mut columns = app
        .world_mut()
        .get_resource_mut::<ColumnStore>()
        .context("the session holds a column store")?;
    let column = columns
        .get(pos)
        .context("the store holds the column")?
        .as_ref()
        .clone();
    columns.remove(pos);
    Ok(column)
}
