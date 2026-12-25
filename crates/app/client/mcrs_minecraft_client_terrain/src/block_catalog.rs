use std::sync::Arc;

use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_model::block_catalog::{self, Catalog};
use mcrs_minecraft_block_model::catalog_failure::CatalogFailure;
use mcrs_minecraft_item_model::item_model_bake::{BakedItems, ItemModels, bake_all as bake_items};
use mcrs_minecraft_item_model::item_model_error::ItemBakeError;
use mcrs_minecraft_mesh_block::block::BlockInfo;
use mcrs_minecraft_render_layout::SpriteEntry;
use mcrs_minecraft_render_sprites::{Animation, AtlasUpdate, STILL, SpriteUpload};
use mcrs_minecraft_render_terrain::{Upload, Uploads};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_set::active_resource_set::ActiveResourceSet;
use mcrs_minecraft_resource_set::atlas::{ObjectSprites, SpriteMark};
use mcrs_minecraft_resource_set::sprite_atlas::SpriteLimits;

#[derive(Resource)]
pub struct BlockCatalog {
    catalog: Option<Catalog>,
    blocks: Arc<Vec<BlockInfo>>,
    baked: Vec<bool>,
    to_bake: Vec<u16>,
    to_bake_objects: Vec<(ResourceLocationBuf, ResourceLocationBuf)>,
    baking: Option<Task<Baked>>,
    foreign_states: bool,
    failures: usize,
    sprite_mark: SpriteMark,
    items_baked: bool,
}

struct Baked {
    catalog: Catalog,
    blocks: Vec<BlockInfo>,
    sprites: Option<Upload>,
    items: ItemBake,
    resolved_objects: Vec<((ResourceLocationBuf, ResourceLocationBuf), u16)>,
}

enum ItemBake {
    Skipped,
    Baked(Box<ItemModels>),
    Failed(ItemBakeError),
}

impl BlockCatalog {
    pub(crate) fn new() -> Self {
        Self {
            catalog: Some(block_catalog::empty()),
            blocks: Arc::new(Vec::new()),
            baked: Vec::new(),
            to_bake: Vec::new(),
            to_bake_objects: Vec::new(),
            baking: None,
            foreign_states: false,
            failures: 0,
            sprite_mark: SpriteMark::default(),
            items_baked: false,
        }
    }

    #[must_use]
    pub(crate) fn idle(&self) -> bool {
        self.to_bake.is_empty() && self.to_bake_objects.is_empty() && self.baking.is_none()
    }

    #[must_use]
    pub(crate) fn shared_blocks(&self) -> Arc<Vec<BlockInfo>> {
        self.blocks.clone()
    }

    #[cfg(test)]
    pub(crate) fn catch_up(&mut self) {
        self.blocks = Arc::new(vec![BlockInfo::default()]);
        self.to_bake.clear();
    }

    pub(crate) fn caught_up(&self) -> bool {
        self.to_bake.is_empty() && self.baking.is_none() && !self.blocks.is_empty()
    }

    pub(crate) fn cover(&mut self, definitions: &BlockDefinitions) {
        if self.baked.len() < definitions.state_count() {
            self.baked.resize(definitions.state_count(), false);
        }
    }

    pub(crate) fn owe(&mut self, state: u16) {
        match self.baked.get_mut(state as usize) {
            Some(true) => {}
            Some(seen) => {
                *seen = true;
                self.to_bake.push(state);
            }
            None if self.foreign_states => {}
            None => {
                self.foreign_states = true;
                error!(
                    state,
                    "the server names block states this corpus has no \
                     definition for; they are drawn as air"
                );
            }
        }
    }

    fn start_baking(
        &mut self,
        pack: &ActiveResourceSet,
        definitions: &Blocks,
        limits: SpriteLimits,
        pool: &'static AsyncComputeTaskPool,
    ) {
        let Some(mut catalog) = self.catalog.take() else {
            return;
        };
        let states = std::mem::take(&mut self.to_bake);
        let objects = std::mem::take(&mut self.to_bake_objects);
        let sprite_mark = self.sprite_mark.clone();
        let definitions = definitions.clone();
        let pack = pack.clone();
        let bake_items_too = !self.items_baked;
        self.items_baked = true;
        self.baking = Some(pool.spawn(async move {
            if bake_items_too {
                catalog.sprites.load_atlases(&pack, limits);
            }
            block_catalog::extend(&pack, &mut catalog, &definitions, &states);
            let items = if bake_items_too {
                let started = bevy::platform::time::Instant::now();
                match bake_items(&pack, &mut catalog.sprites) {
                    Ok(BakedItems {
                        models: items,
                        problems,
                        content_errors,
                        colormap_errors,
                    }) => {
                        for problem in &problems {
                            warn!("{problem}");
                        }
                        for error in &content_errors {
                            warn!("content error: {error}");
                        }
                        for error in &colormap_errors {
                            warn!("{error}");
                        }
                        info!(items = items.by_id.len(), elapsed = ?started.elapsed(), "baked the item models");
                        ItemBake::Baked(Box::new(items))
                    }
                    Err(reason) => ItemBake::Failed(reason),
                }
            } else {
                ItemBake::Skipped
            };
            let mut resolved_objects = Vec::new();
            for (atlas, sprite) in objects {
                if let Some(id) = catalog.sprites.intern_object(
                    &pack,
                    atlas.as_location(),
                    sprite.as_location(),
                ) {
                    resolved_objects.push(((atlas, sprite), id));
                }
            }
            for notice in catalog.sprites.take_notices() {
                warn!("{notice}");
            }
            let blocks = catalog.blocks.clone();
            let sprites = catalog
                .sprites
                .delta(&sprite_mark)
                .map(|delta| {
                    Upload::Sprites(SpriteUpload {
                        atlases: delta
                            .arrays
                            .into_iter()
                            .map(|array| AtlasUpdate {
                                size: array.size,
                                layers: array.layers,
                                first: array.first,
                                mips: array.mips,
                            })
                            .collect(),
                        table_from: delta.first_sprite,
                        table: delta
                            .sprites
                            .iter()
                            .map(|sprite| SpriteEntry {
                                array_layer: u32::from(sprite.array) << 16
                                    | u32::from(sprite.layer),
                                animation: sprite.animation.map_or(STILL, u32::from),
                            })
                            .collect(),
                        animations: delta
                            .animations
                            .iter()
                            .map(|animation| Animation {
                                first_layer: u32::from(animation.first_layer),
                                count: animation.count,
                                frametime: animation.frametime,
                                interpolate: u32::from(animation.interpolate),
                            })
                            .collect(),
                    })
                });
            Baked {
                catalog,
                blocks,
                sprites,
                items,
                resolved_objects,
            }
        }));
    }

    fn publish(&mut self, baked: Baked, uploads: &Uploads) -> Option<ItemModels> {
        if let Some(sprites) = baked.sprites {
            self.sprite_mark = baked.catalog.sprites.mark();
            uploads.push(sprites);
        }
        for failure in baked.catalog.failures.iter().skip(self.failures) {
            if let CatalogFailure::Texture(_) = failure {
                warn!("{failure}");
            } else {
                warn!("no model for {failure}");
            }
        }
        self.failures = baked.catalog.failures.len();
        self.catalog = Some(baked.catalog);
        self.blocks = Arc::new(baked.blocks);
        match baked.items {
            ItemBake::Skipped => None,
            ItemBake::Baked(items) => Some(*items),
            ItemBake::Failed(reason) => {
                error!("cannot bake the item models, so items are not drawn: {reason}");
                None
            }
        }
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates only on the frame that starts a bake for new block states or publishes its result"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
pub(crate) fn bake_catalog(
    mut catalog: ResMut<BlockCatalog>,
    uploads: Res<Uploads>,
    pack: Res<ActiveResourceSet>,
    definitions: Res<Blocks>,
    device: Option<Res<RenderDevice>>,
    mut objects: Option<ResMut<ObjectSprites>>,
    mut commands: Commands,
) {
    let catalog = &mut *catalog;
    if let Some(task) = catalog.baking.as_mut()
        && let Some(mut baked) = check_ready(task)
    {
        catalog.baking = None;
        if !baked.resolved_objects.is_empty()
            && let Some(objects) = objects.as_deref_mut()
        {
            for ((atlas, sprite), id) in std::mem::take(&mut baked.resolved_objects) {
                objects.insert(atlas, sprite, id);
            }
        }
        if let Some(items) = catalog.publish(baked, &uploads) {
            commands.insert_resource(items);
        }
    }
    if catalog.baking.is_none() {
        if let Some(mut objects) = objects {
            objects
                .bypass_change_detection()
                .drain_pending(&mut catalog.to_bake_objects);
        }
        if !catalog.to_bake.is_empty()
            || !catalog.to_bake_objects.is_empty()
            || !catalog.items_baked
        {
            let limits = device.map_or_else(SpriteLimits::default, |device| {
                let limits = device.limits();
                SpriteLimits {
                    side: limits.max_texture_dimension_2d,
                    layers: limits.max_texture_array_layers as usize,
                }
            });
            catalog.start_baking(&pack, &definitions, limits, AsyncComputeTaskPool::get());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_section_is_meshed_before_the_catalog_reaches_the_states_it_holds() {
        let mut catalog = BlockCatalog::new();
        assert!(!catalog.caught_up(), "nothing has been baked yet");

        catalog.blocks = Arc::new(vec![BlockInfo::default()]);
        assert!(catalog.caught_up());

        catalog.to_bake.push(7);
        assert!(
            !catalog.caught_up(),
            "a state the catalog still owes holds the mesher back"
        );
    }

    mod jar {
        use super::*;
        use mcrs_minecraft_resource::rl;
        use mcrs_minecraft_resource_set::atlas::MISSING_SPRITE_INDEX;
        use mcrs_minecraft_resource_set::resource_set::ResourceSet;

        #[test]
        fn bake_catalog_drains_pending_objects_resolves_and_pushes_sprites() {
            let mut app = App::new();
            app.add_plugins(bevy::app::TaskPoolPlugin::default());
            let uploads = Uploads::default();
            let pack = ActiveResourceSet(ResourceSet::shared_corpus().unwrap());
            let mut catalog = BlockCatalog::new();
            catalog
                .catalog
                .as_mut()
                .unwrap()
                .sprites
                .load_atlases(&pack, SpriteLimits::default());
            catalog.items_baked = true;
            let mut objects = ObjectSprites::default();
            let stone = (rl!("minecraft:blocks"), rl!("minecraft:block/stone"));
            let flame = (rl!("minecraft:particles"), rl!("minecraft:flame"));
            for (atlas, sprite) in [stone, flame] {
                assert_eq!(objects.resolve_or_queue(atlas, sprite), None);
            }
            app.insert_resource(catalog)
                .insert_resource(uploads.clone())
                .insert_resource(pack)
                .insert_resource(Blocks(Arc::clone(
                    &mcrs_minecraft_registry_fixtures::test_corpus().0.0,
                )))
                .insert_resource(objects)
                .add_systems(Update, bake_catalog);

            let before = app.world().resource_ref::<ObjectSprites>().last_changed();
            app.update();
            assert_eq!(
                app.world().resource_ref::<ObjectSprites>().last_changed(),
                before
            );

            while !app
                .world()
                .resource::<BlockCatalog>()
                .baking
                .as_ref()
                .is_none_or(Task::is_finished)
            {
                std::thread::yield_now();
            }
            app.update();
            assert!(app.world().resource::<BlockCatalog>().idle());
            assert_ne!(
                app.world().resource_ref::<ObjectSprites>().last_changed(),
                before
            );
            for (atlas, sprite) in [stone, flame] {
                let id = app
                    .world_mut()
                    .resource_mut::<ObjectSprites>()
                    .resolve_or_queue(atlas, sprite);
                assert!(
                    matches!(id, Some(id) if id != MISSING_SPRITE_INDEX),
                    "{atlas} {sprite}: {id:?}"
                );
            }
            assert!(matches!(uploads.pop(), Some(Upload::Sprites(_))));
        }
    }
}
