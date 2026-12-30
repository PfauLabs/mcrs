package mcrs.data;

import com.google.gson.JsonObject;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.renderer.extract.LevelExtractor;
import net.minecraft.core.Holder;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.Difficulty;
import net.minecraft.world.attribute.EnvironmentAttributeSystem;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntitySpawnReason;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.decoration.ArmorStand;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.dimension.DimensionType;

final class BabyProbe extends ClientLevel {
    private RegistryAccess access;

    private BabyProbe(
        final ClientPacketListener connection,
        final ClientLevel.ClientLevelData levelData,
        final ResourceKey<Level> dimension,
        final Holder<DimensionType> dimensionType,
        final LevelExtractor extractor
    ) {
        super(connection, levelData, dimension, dimensionType, 0, 0, extractor, 0);
    }

    static BabyProbe allocate(final RegistryAccess access) throws ReflectiveOperationException {
        Field field = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        field.setAccessible(true);
        BabyProbe probe = (BabyProbe) ((sun.misc.Unsafe) field.get(null)).allocateInstance(BabyProbe.class);
        probe.access = access;
        return probe;
    }

    JsonObject baby(final EntityType<?> type, final Class<?> leaf) throws ReflectiveOperationException {
        if (!LivingEntity.class.isAssignableFrom(leaf) || leaf.getMethod("isBaby").getDeclaringClass() == LivingEntity.class) {
            return null;
        }
        Entity entity = type.create(this, EntitySpawnReason.COMMAND);
        if (entity instanceof ArmorStand stand) {
            Method small = ArmorStand.class.getDeclaredMethod("setSmall", boolean.class);
            small.setAccessible(true);
            small.invoke(stand, true);
        } else if (entity instanceof Mob mob) {
            mob.setBaby(true);
        } else {
            throw new IllegalStateException("no way to make a baby of " + BuiltInRegistries.ENTITY_TYPE.getKey(type));
        }
        LivingEntity living = (LivingEntity) entity;
        if (!living.isBaby()) {
            return null;
        }
        if (living.getScale() != 1.0F) {
            throw new IllegalStateException("scale is not 1 for " + BuiltInRegistries.ENTITY_TYPE.getKey(type));
        }
        EntityDimensions size = living.getDimensions(Pose.STANDING);
        JsonObject baby = new JsonObject();
        baby.addProperty("width", size.width());
        baby.addProperty("height", size.height());
        baby.addProperty("eye_height", size.eyeHeight());
        baby.addProperty("age_scale", living.getAgeScale());
        return baby;
    }

    @Override
    public boolean isClientSide() {
        return true;
    }

    @Override
    public RegistryAccess registryAccess() {
        return this.access;
    }

    @Override
    public FeatureFlagSet enabledFeatures() {
        return FeatureFlags.REGISTRY.allFlags();
    }

    @Override
    public ClientLevel.ClientLevelData getLevelData() {
        return new ClientLevel.ClientLevelData(Difficulty.NORMAL, false, false);
    }

    @Override
    public EnvironmentAttributeSystem environmentAttributes() {
        return EnvironmentAttributeSystem.builder().build();
    }

    @Override
    public RandomSource getRandom() {
        return RandomSource.create(0);
    }

    @Override
    public int getNextEntityId() {
        return 0;
    }
}
