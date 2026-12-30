package mcrs.data;

import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.RegistryAccess;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.packs.PackResources;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;

final class VanillaWorld {
    private VanillaWorld() {}

    static PackResources pack() {
        return ServerPacksSource.createVanillaPackSource().fullResources();
    }

    static RegistryAccess.Frozen registries(final MultiPackResourceManager resources) {
        LayeredRegistryAccess<RegistryLayer> layers = RegistryLayer.createRegistryAccess();
        RegistryAccess.Frozen loaded = BlockDefinitionDumper.loadWorldRegistries(resources, layers);
        return layers.replaceFrom(RegistryLayer.WORLD, loaded).compositeAccess();
    }
}
