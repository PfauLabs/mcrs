package mcrs.data;

import java.lang.reflect.Field;
import java.util.List;
import java.util.concurrent.Executor;
import java.util.function.Predicate;
import net.minecraft.core.BlockPos;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.CustomSpawner;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.EntityBlock;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.dimension.LevelStem;
import net.minecraft.world.level.entity.EntityTypeTest;
import net.minecraft.world.level.storage.LevelStorageSource;
import net.minecraft.world.level.storage.ServerLevelData;
import net.minecraft.world.phys.AABB;

final class MenuProbe extends ServerLevel {
    private static final MenuProbe LEVEL = allocate();

    private BlockPos pos;
    private BlockState state;

    private MenuProbe(
        final MinecraftServer server,
        final Executor executor,
        final LevelStorageSource.LevelStorageAccess storage,
        final ServerLevelData levelData,
        final ResourceKey<Level> dimension,
        final LevelStem stem,
        final List<CustomSpawner> spawners
    ) {
        super(server, executor, storage, levelData, dimension, stem, spawners, false);
    }

    static boolean opensMenu(final BlockState state, final BlockPos pos) {
        LEVEL.pos = pos;
        LEVEL.state = state;
        return state.getMenuProvider(LEVEL, pos) != null;
    }

    private static MenuProbe allocate() {
        try {
            Field field = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
            field.setAccessible(true);
            return (MenuProbe) ((sun.misc.Unsafe) field.get(null)).allocateInstance(MenuProbe.class);
        } catch (ReflectiveOperationException failure) {
            throw new IllegalStateException("cannot allocate the level of the menu probe", failure);
        }
    }

    @Override
    public BlockState getBlockState(final BlockPos at) {
        return at.equals(this.pos) ? this.state : Blocks.AIR.defaultBlockState();
    }

    @Override
    public BlockEntity getBlockEntity(final BlockPos at) {
        return at.equals(this.pos) && this.state.getBlock() instanceof EntityBlock owner ? owner.newBlockEntity(at, this.state) : null;
    }

    @Override
    public <T extends Entity> List<T> getEntities(
        final EntityTypeTest<Entity, T> type, final AABB box, final Predicate<? super T> selector
    ) {
        return List.of();
    }
}
