package mcrs.oracle;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import net.minecraft.SharedConstants;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;

public final class WorldRegistryIdsOracle {
    public static void main(final String[] args) throws Exception {
        Path outDir = Path.of(args[0]);
        Files.createDirectories(outDir);

        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();

        try (MultiPackResourceManager resources = new MultiPackResourceManager(
                PackType.SERVER_DATA, List.of(ServerPacksSource.createVanillaPackSource().fullResources())
            )) {
            RegistryAccess.Frozen loaded = PlacementOracle.loadWorldRegistries(resources);
            Map<String, StringBuilder> byRegistry = new TreeMap<>();
            for (RegistryDataLoader.RegistryData<?> data : RegistryDataLoader.WORLD_REGISTRIES) {
                Registry<?> registry = loaded.lookupOrThrow(data.key());
                if (registry.size() == 0) {
                    continue;
                }
                byRegistry.put(registry.key().identifier().toString(), lines(registry));
            }
            StringBuilder text = new StringBuilder();
            byRegistry.values().forEach(text::append);
            Path file = outDir.resolve("world_registry_ids.txt");
            Files.writeString(file, text.toString(), StandardCharsets.UTF_8);
            System.out.println("wrote " + file + " (" + byRegistry.size() + " registries)");
        }
    }

    private static <T> StringBuilder lines(final Registry<T> registry) {
        StringBuilder lines = new StringBuilder();
        String name = registry.key().identifier().toString();
        for (int id = 0; id < registry.size(); id++) {
            lines.append(name).append(' ').append(id).append(' ')
                .append(registry.getKey(registry.byId(id))).append('\n');
        }
        return lines;
    }
}
