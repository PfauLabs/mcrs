package mcrs.data;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.NativeImage;
import java.io.IOException;
import java.io.InputStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import net.minecraft.SharedConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.color.block.BlockColors;
import net.minecraft.client.color.block.BlockTintSource;
import net.minecraft.client.multiplayer.ClientChunkCache;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.BiomeColors;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.ColorResolver;
import net.minecraft.world.level.DryFoliageColor;
import net.minecraft.world.level.FoliageColor;
import net.minecraft.world.level.GrassColor;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.PalettedContainer;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.dimension.BuiltinDimensionTypes;
import net.minecraft.world.level.dimension.DimensionType;

public final class BiomeTintOracle {
    private static final Gson LINE = new GsonBuilder().disableHtmlEscaping().create();
    private static final int FORMAT = 1;
    private static final int[] RADII = {0, 2, 7};
    private static final int NOISE_CELLS = 24;
    private static final int NOISE_FIRST = -84;
    private static final int NOISE_STEP = 7;
    private static final int[][] NOISE_POINTS = {
        {0, 0}, {16, 0}, {0, 16}, {-1, -1}, {100, -200}, {-1000, 1000}, {1000000, -1000000}, {29999983, 29999983}
    };
    private static final Map<String, ColorResolver> LAYERS = layers();

    private record Change(String axis, int from, String biome) {}

    private record Line(int[] radii, int x, int xEnd, int[] ys, int z) {}

    private record World(String name, String biome, List<Change> changes, int[][] chunks, Line line) {
        String biomeAt(final int x, final int y) {
            String result = this.biome;
            for (Change change : this.changes) {
                if ((change.axis().equals("x") ? x : y) >= change.from()) {
                    result = change.biome();
                }
            }
            return result;
        }
    }

    private static final int[][] AROUND = {{-1, 0}, {0, 0}, {-1, 1}, {0, 1}};
    private static final World[] WORLDS = {
        new World("column_border", "plains", List.of(new Change("x", 0, "cherry_grove")), AROUND,
            new Line(RADII, -8, 7, new int[] {64}, 16)),
        new World("height_border", "plains", List.of(new Change("y", 64, "dark_forest")), AROUND,
            new Line(RADII, 0, 0, new int[] {62, 63, 64, 65}, 16)),
        new World("swamp_border", "plains", List.of(new Change("x", 0, "swamp")), AROUND,
            new Line(RADII, -8, 7, new int[] {64}, 16)),
        new World("chunk_not_held", "cherry_grove", List.of(), new int[][] {{0, 0}},
            new Line(new int[] {0, 2}, 12, 17, new int[] {64}, 8)),
        new World("height_limits", "cherry_grove",
            List.of(new Change("y", -63, "plains"), new Change("y", 319, "dark_forest")), AROUND,
            new Line(new int[] {0, 2}, 0, 0, new int[] {-65, -64, -63, 318, 319, 320}, 16)),
    };

    private BiomeTintOracle() {}

    public static void main(final String[] args) {
        int status;
        try {
            SharedConstants.tryDetectVersion();
            Bootstrap.bootStrap();
            Path out = Path.of(args[0]);
            Files.createDirectories(out);
            loadColormaps();
            RegistryAccess.Frozen registries = loadRegistries();
            Options options = installOptions();
            StringBuilder text = new StringBuilder("{\n");
            text.append("\"format\": ").append(FORMAT).append(",\n");
            text.append("\"game_version\": ").append(LINE.toJson(SharedConstants.getCurrentVersion().id())).append(",\n");
            text.append("\"radius\": ").append(LINE.toJson(radius(options))).append(",\n");
            rows(text, "blocks", blocks(options, registries));
            rows(text, "biomes", biomes(registries));
            Biome swamp = biome(registries, "swamp").value();
            text.append("\"swamp_noise\": {\n");
            text.append("\"first\": ").append(NOISE_FIRST).append(", \"step\": ").append(NOISE_STEP).append(",\n");
            rows(text, "rows", noiseRows(swamp));
            JsonArray points = new JsonArray();
            for (int[] point : NOISE_POINTS) {
                JsonArray row = new JsonArray();
                row.add(point[0]);
                row.add(point[1]);
                row.add(noise(point[0], point[1]));
                row.add(hex(swamp.getGrassColor(point[0], point[1])));
                points.add(row);
            }
            text.append("\"points\": ").append(LINE.toJson(points)).append("\n},\n");
            rows(text, "worlds", worlds(options, registries));
            text.setLength(text.length() - 2);
            text.append("\n}\n");
            Files.writeString(out.resolve("biome_tint.json"), text.toString(), StandardCharsets.UTF_8);
            status = 0;
        } catch (Throwable failure) {
            failure.printStackTrace();
            status = 1;
        }
        System.exit(status);
    }

    private static Map<String, ColorResolver> layers() {
        Map<String, ColorResolver> layers = new LinkedHashMap<>();
        layers.put("grass", BiomeColors.GRASS_COLOR_RESOLVER);
        layers.put("foliage", BiomeColors.FOLIAGE_COLOR_RESOLVER);
        layers.put("dry_foliage", BiomeColors.DRY_FOLIAGE_COLOR_RESOLVER);
        layers.put("water", BiomeColors.WATER_COLOR_RESOLVER);
        return layers;
    }

    private static void rows(final StringBuilder text, final String name, final List<?> rows) {
        text.append('"').append(name).append("\": [\n");
        for (int index = 0; index < rows.size(); index++) {
            text.append(LINE.toJson(rows.get(index))).append(index + 1 < rows.size() ? ",\n" : "\n");
        }
        text.append("],\n");
    }

    private static String hex(final int color) {
        return String.format("%06X", color & 0xFFFFFF);
    }

    private static void loadColormaps() throws IOException {
        GrassColor.init(colormap("grass"));
        FoliageColor.init(colormap("foliage"));
        DryFoliageColor.init(colormap("dry_foliage"));
    }

    private static int[] colormap(final String name) throws IOException {
        String path = "/assets/minecraft/textures/colormap/" + name + ".png";
        try (InputStream stream = Minecraft.class.getResourceAsStream(path); NativeImage image = NativeImage.read(stream)) {
            return image.makePixelArray();
        }
    }

    private static RegistryAccess.Frozen loadRegistries() {
        try (MultiPackResourceManager resources = new MultiPackResourceManager(
            PackType.SERVER_DATA, List.of(ServerPacksSource.createVanillaPackSource().fullResources())
        )) {
            LayeredRegistryAccess<RegistryLayer> layers = RegistryLayer.createRegistryAccess();
            RegistryAccess.Frozen loaded = BlockDefinitionDumper.loadWorldRegistries(resources, layers);
            return layers.replaceFrom(RegistryLayer.WORLD, loaded).compositeAccess();
        }
    }

    private static Holder.Reference<Biome> biome(final RegistryAccess registries, final String name) {
        return registries.lookupOrThrow(Registries.BIOME)
            .getOrThrow(ResourceKey.create(Registries.BIOME, Identifier.withDefaultNamespace(name)));
    }

    @SuppressWarnings("unchecked")
    private static <T> T allocate(final Class<T> type) throws ReflectiveOperationException {
        Field field = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        field.setAccessible(true);
        return (T) ((sun.misc.Unsafe) field.get(null)).allocateInstance(type);
    }

    private static void put(final Class<?> owner, final Object target, final String name, final Object value)
        throws ReflectiveOperationException {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        field.set(target, value);
    }

    private static Options installOptions() throws Exception {
        Minecraft minecraft = allocate(Minecraft.class);
        put(Minecraft.class, null, "instance", minecraft);
        Path directory = Files.createTempDirectory("biome-tint");
        Options options = new Options(minecraft, directory.toFile());
        put(Minecraft.class, minecraft, "options", options);
        return options;
    }

    private static JsonObject radius(final Options options) {
        int initial = options.biomeBlendRadius().get();
        JsonArray accepted = new JsonArray();
        for (int value = -2; value <= 16; value++) {
            if (options.biomeBlendRadius().values().validateValue(value).isPresent()) {
                accepted.add(value);
            }
        }
        JsonObject row = new JsonObject();
        row.addProperty("default", initial);
        row.add("accepted", accepted);
        return row;
    }

    private static final class SyntheticLevel extends ClientLevel {
        RegistryAccess registries;
        DimensionType type;
        PalettedContainerFactory containers;
        ClientChunkCache chunks;

        private SyntheticLevel() {
            super(null, null, null, null, 0, 0, null, 0);
        }

        @Override
        public RegistryAccess registryAccess() {
            return this.registries;
        }

        @Override
        public DimensionType dimensionType() {
            return this.type;
        }

        @Override
        public PalettedContainerFactory palettedContainerFactory() {
            return this.containers;
        }

        @Override
        public ClientChunkCache getChunkSource() {
            return this.chunks;
        }

        @Override
        public int getBlockTint(final BlockPos pos, final ColorResolver resolver) {
            return this.calculateBlockTint(pos, resolver);
        }
    }

    private static SyntheticLevel level(final RegistryAccess registries, final World world) throws ReflectiveOperationException {
        SyntheticLevel level = allocate(SyntheticLevel.class);
        level.registries = registries;
        level.type = registries.lookupOrThrow(Registries.DIMENSION_TYPE).getOrThrow(BuiltinDimensionTypes.OVERWORLD).value();
        level.containers = PalettedContainerFactory.create(registries);
        level.chunks = new ClientChunkCache(level, 2);
        Field field = ClientChunkCache.class.getDeclaredField("storage");
        field.setAccessible(true);
        Object storage = field.get(level.chunks);
        Method index = storage.getClass().getDeclaredMethod("getIndex", int.class, int.class);
        index.setAccessible(true);
        Method replace = storage.getClass().getDeclaredMethod("replace", int.class, LevelChunk.class);
        replace.setAccessible(true);
        for (int[] position : world.chunks()) {
            LevelChunk chunk = new LevelChunk(level, new ChunkPos(position[0], position[1]));
            fill(registries, world, chunk);
            replace.invoke(storage, index.invoke(storage, position[0], position[1]), chunk);
        }
        return level;
    }

    private static void fill(final RegistryAccess registries, final World world, final LevelChunk chunk) {
        Map<String, Holder<Biome>> holders = new TreeMap<>();
        for (int section = 0; section < chunk.getSectionsCount(); section++) {
            LevelChunkSection target = chunk.getSection(section);
            PalettedContainer<Holder<Biome>> biomes = (PalettedContainer<Holder<Biome>>) target.getBiomes();
            int minY = chunk.getSectionYFromSectionIndex(section) << 4;
            for (int y = 0; y < 16; y++) {
                for (int z = 0; z < 16; z++) {
                    for (int x = 0; x < 16; x++) {
                        String name = world.biomeAt(chunk.getPos().getMinBlockX() + x, minY + y);
                        biomes.set(x, y, z, holders.computeIfAbsent(name, key -> biome(registries, key)));
                    }
                }
            }
        }
    }

    private static List<JsonObject> blocks(final Options options, final RegistryAccess registries)
        throws ReflectiveOperationException {
        options.biomeBlendRadius().set(0);
        BlockColors colors = BlockColors.createDefault();
        int[][] chunk = {{0, 0}};
        SyntheticLevel plains = level(registries, new World("", "plains", List.of(), chunk, null));
        SyntheticLevel cherry = level(registries, new World("", "cherry_grove", List.of(), chunk, null));
        SyntheticLevel stacked = level(registries, new World("", "plains", List.of(new Change("y", 64, "cherry_grove")), chunk, null));
        SyntheticLevel[] levels = {plains, cherry, stacked};
        BlockPos pos = new BlockPos(8, 64, 8);
        List<JsonObject> rows = new ArrayList<>();
        for (Block block : BuiltInRegistries.BLOCK) {
            Map<String, JsonArray> byProperties = new LinkedHashMap<>();
            for (BlockState state : block.getStateDefinition().getPossibleStates()) {
                List<BlockTintSource> sources = colors.getTintSources(state);
                if (sources.isEmpty()) {
                    continue;
                }
                JsonArray tints = new JsonArray();
                for (BlockTintSource source : sources) {
                    JsonArray tint = new JsonArray();
                    for (SyntheticLevel level : levels) {
                        tint.add(hex(source.colorInWorld(state, level, pos)));
                    }
                    tints.add(tint);
                }
                String key = properties(state, colors.getColoringProperties(block));
                JsonArray previous = byProperties.putIfAbsent(key, tints);
                if (previous != null && !previous.equals(tints)) {
                    throw new IllegalStateException(state + " has another tint than " + key);
                }
            }
            byProperties.forEach((key, tints) -> {
                JsonObject row = new JsonObject();
                row.addProperty("block", BuiltInRegistries.BLOCK.getKey(block) + key);
                row.add("tints", tints);
                rows.add(row);
            });
        }
        return rows;
    }

    private static String properties(final BlockState state, final java.util.Set<Property<?>> wanted) {
        StringBuilder text = new StringBuilder();
        for (Property<?> property : state.getProperties()) {
            if (wanted.contains(property)) {
                text.append(text.isEmpty() ? "[" : ",").append(property.getName()).append('=').append(value(state, property));
            }
        }
        return text.isEmpty() ? "" : text.append(']').toString();
    }

    private static <T extends Comparable<T>> String value(final BlockState state, final Property<T> property) {
        return property.getName(state.getValue(property));
    }

    private static List<JsonArray> biomes(final RegistryAccess registries) {
        Registry<Biome> registry = registries.lookupOrThrow(Registries.BIOME);
        Map<String, JsonArray> rows = new TreeMap<>();
        for (Map.Entry<ResourceKey<Biome>, Biome> entry : registry.entrySet()) {
            JsonArray row = new JsonArray();
            row.add(entry.getKey().identifier().toString());
            for (ColorResolver resolver : LAYERS.values()) {
                row.add(hex(resolver.getColor(entry.getValue(), 0, 0)));
            }
            rows.put(entry.getKey().identifier().toString(), row);
        }
        return new ArrayList<>(rows.values());
    }

    private static float noise(final int x, final int z) {
        return (float) Biome.BIOME_INFO_NOISE.get(x * 0.0225, z * 0.0225);
    }

    private static List<JsonObject> noiseRows(final Biome swamp) {
        List<JsonObject> rows = new ArrayList<>();
        for (int row = 0; row < NOISE_CELLS; row++) {
            int z = NOISE_FIRST + row * NOISE_STEP;
            JsonArray values = new JsonArray();
            StringBuilder grass = new StringBuilder();
            for (int column = 0; column < NOISE_CELLS; column++) {
                int x = NOISE_FIRST + column * NOISE_STEP;
                values.add(noise(x, z));
                grass.append(switch (hex(swamp.getGrassColor(x, z))) {
                    case "4C763C" -> 'D';
                    case "6A7039" -> 'L';
                    case String other -> throw new IllegalStateException("swamp grass " + other);
                });
            }
            JsonObject json = new JsonObject();
            json.addProperty("z", z);
            json.addProperty("grass", grass.toString());
            json.add("noise", values);
            rows.add(json);
        }
        return rows;
    }

    private static List<JsonObject> worlds(final Options options, final RegistryAccess registries)
        throws ReflectiveOperationException {
        List<JsonObject> rows = new ArrayList<>();
        for (World world : WORLDS) {
            SyntheticLevel level = level(registries, world);
            JsonObject setup = new JsonObject();
            setup.addProperty("name", world.name());
            setup.addProperty("biome", "minecraft:" + world.biome());
            JsonArray changes = new JsonArray();
            for (Change change : world.changes()) {
                JsonObject json = new JsonObject();
                json.addProperty("axis", change.axis());
                json.addProperty("from", change.from());
                json.addProperty("biome", "minecraft:" + change.biome());
                changes.add(json);
            }
            setup.add("changes", changes);
            setup.add("held_chunks", LINE.toJsonTree(world.chunks()));
            Line line = world.line();
            setup.addProperty("first_x", line.x());
            setup.addProperty("z", line.z());
            rows.add(setup);
            for (int radius : line.radii()) {
                options.biomeBlendRadius().set(radius);
                for (int y : line.ys()) {
                    JsonObject row = new JsonObject();
                    row.addProperty("world", world.name());
                    row.addProperty("radius", options.biomeBlendRadius().get());
                    row.addProperty("y", y);
                    for (Map.Entry<String, ColorResolver> layer : LAYERS.entrySet()) {
                        JsonArray tints = new JsonArray();
                        for (int x = line.x(); x <= line.xEnd(); x++) {
                            tints.add(hex(level.calculateBlockTint(new BlockPos(x, y, line.z()), layer.getValue())));
                        }
                        row.add(layer.getKey(), tints);
                    }
                    rows.add(row);
                }
            }
        }
        return rows;
    }
}
