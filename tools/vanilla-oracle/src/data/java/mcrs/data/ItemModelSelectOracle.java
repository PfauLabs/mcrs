package mcrs.data;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import com.mojang.serialization.JsonOps;
import com.mojang.serialization.MapCodec;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import net.minecraft.SharedConstants;
import net.minecraft.client.core.registries.BuiltInClientRegistries;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.ClientRegistryLayer;
import net.minecraft.client.renderer.item.ClientItem;
import net.minecraft.client.renderer.item.ItemModel;
import net.minecraft.client.renderer.item.ItemModelResolver;
import net.minecraft.client.renderer.item.ItemStackRenderState;
import net.minecraft.client.renderer.item.MissingItemModel;
import net.minecraft.client.renderer.item.SelectItemModel;
import net.minecraft.client.renderer.item.properties.select.SelectItemModelProperty;
import net.minecraft.client.resources.model.ResolvableModel;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponentInitializers;
import net.minecraft.core.component.DataComponentPatch;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.ReloadableServerRegistries;
import net.minecraft.server.packs.PackLocationInfo;
import net.minecraft.server.packs.PackResources;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.PathPackResources;
import net.minecraft.server.packs.repository.PackSource;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagLoader;
import net.minecraft.util.PlaceholderLookupProvider;
import net.minecraft.util.RegistryContextSwapper;
import net.minecraft.util.Util;
import net.minecraft.world.item.ItemDisplayContext;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;
import org.joml.Matrix4f;
import org.joml.Matrix4fc;

public final class ItemModelSelectOracle {
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().serializeNulls().disableHtmlEscaping().create();
    private static final String EMPTY = "{\"type\":\"minecraft:empty\"}";
    private static final String CUSTOM_ENCHANTMENT = "{\"description\":\"custom\",\"supported_items\":\"minecraft:diamond_sword\","
        + "\"weight\":1,\"max_level\":1,\"min_cost\":{\"base\":1,\"per_level_above_first\":0},"
        + "\"max_cost\":{\"base\":2,\"per_level_above_first\":0},\"anvil_cost\":1,\"slots\":[\"mainhand\"]}";

    private record Stack(String name, String item, String patch) {}

    private record Sel(String name, String component, String cases, boolean fallback) {
        String fields() {
            List<String> parts = new ArrayList<>();
            if (component != null) {
                parts.add("\"component\":" + component);
            }
            if (cases != null) {
                parts.add("\"cases\":" + cases);
            }
            return String.join(",", parts);
        }
    }

    private record Load(SelectItemModel.Unbaked model, RegistryContextSwapper swapper, String error) {}

    private record World(String name, RegistryAccess access) {}

    private static final class Marker implements ItemModel.Unbaked, ItemModel {
        private final String label;

        Marker(final String label) {
            this.label = label;
        }

        @Override
        public MapCodec<? extends ItemModel.Unbaked> type() {
            return null;
        }

        @Override
        public ItemModel bake(final ItemModel.BakingContext context, final Matrix4fc transformation) {
            return this;
        }

        @Override
        public void resolveDependencies(final ResolvableModel.Resolver resolver) {}

        @Override
        public void update(
            final ItemStackRenderState output, final ItemStack item, final ItemModelResolver resolver,
            final ItemDisplayContext displayContext, final ClientLevel level,
            final net.minecraft.world.entity.ItemOwner owner, final int seed
        ) {}
    }

    private ItemModelSelectOracle() {}

    private static String when(final String value) {
        return "{\"when\":" + value + ",\"model\":" + EMPTY + "}";
    }

    private static String list(final String... cases) {
        return "[" + String.join(",", cases) + "]";
    }

    private static List<Sel> files() {
        String sharp1 = "{\"minecraft:sharpness\":1}";
        String custom1 = "{\"mcrs:custom\":1}";
        String ench = "\"minecraft:enchantments\"";
        List<Sel> out = new ArrayList<>(List.of(
            new Sel("ench_known", ench, list(when(sharp1), when("{\"minecraft:sharpness\":3}")), true),
            new Sel("ench_unknown_first", ench, list(when(custom1), when(sharp1)), true),
            new Sel("ench_unknown_only", ench, list(when(custom1)), true),
            new Sel("ench_list_when", ench, list(when("[" + sharp1 + "," + custom1 + "]")), true),
            new Sel("ench_mixed_map", ench, list(when("{\"mcrs:custom\":1,\"minecraft:sharpness\":1}")), true),
            new Sel("ench_two", ench, list(when("{\"minecraft:sharpness\":1,\"minecraft:fire_aspect\":1}")), true),
            new Sel("ench_empty_map", ench, list(when("{}")), true),
            new Sel("ench_empty_and_unknown", ench, list(when("{}"), when(custom1)), true),
            new Sel("ench_no_fallback", ench, list(when(sharp1)), false),
            new Sel("bare_component_name", "\"enchantments\"", list(when(sharp1)), true),
            new Sel("potion_healing", "\"minecraft:potion_contents\"", list(when("{\"potion\":\"minecraft:healing\"}")), true),
            new Sel("repairable_tag", "\"minecraft:repairable\"", list(when("{\"items\":\"#minecraft:diamond_tool_materials\"}")), true),
            new Sel("repairable_tag_unknown", "\"minecraft:repairable\"", list(when("{\"items\":\"#mcrs:unknown\"}")), true),
            new Sel("resistant_tag", "\"minecraft:damage_resistant\"", list(when("{\"types\":\"#minecraft:is_fire\"}")), true),
            new Sel("resistant_tag_unknown", "\"minecraft:damage_resistant\"", list(when("{\"types\":\"#mcrs:unknown\"}")), true),
            new Sel("resistant_tag_list_when", "\"minecraft:damage_resistant\"", list(when("[{\"types\":\"#mcrs:unknown\"},{\"types\":\"#minecraft:is_fire\"}]")), true),
            new Sel("damage_int", "\"minecraft:damage\"", list(when("0"), when("1555")), true),
            new Sel("unbreakable_unit", "\"minecraft:unbreakable\"", list(when("{}")), true),
            new Sel("custom_data_flag", "\"minecraft:custom_data\"", list(when("\"{flag:1b}\"")), true),
            new Sel("name_red", "\"minecraft:custom_name\"", list(when("{\"text\":\"x\",\"color\":\"red\"}")), true),
            new Sel("name_rgb", "\"minecraft:custom_name\"", list(when("{\"text\":\"x\",\"color\":\"#FF5555\"}")), true),
            new Sel("name_text_object", "\"minecraft:custom_name\"", list(when("{\"text\":\"x\"}")), true),
            new Sel("name_string", "\"minecraft:custom_name\"", list(when("\"x\"")), true),
            new Sel("name_red_and_rgb", "\"minecraft:custom_name\"", list(
                when("{\"text\":\"x\",\"color\":\"red\"}"), when("{\"text\":\"x\",\"color\":\"#FF5555\"}")), true),
            new Sel("lore_one_value", "\"minecraft:lore\"", list(when("[\"a\",\"b\"]")), true),
            new Sel("lore_two_values", "\"minecraft:lore\"", list(when("[[\"a\"],[\"b\"]]")), true),
            new Sel("error_level_zero", ench, list(when("{\"minecraft:sharpness\":0}")), true),
            new Sel("error_value_string", ench, list(when("\"x\"")), true),
            new Sel("error_one_bad_case", ench, list(when(sharp1), when("{\"minecraft:sharpness\":0}")), true),
            new Sel("error_unknown_component", "\"mcrs:unknown\"", list(when("{}")), true),
            new Sel("error_no_cases", ench, "[]", true),
            new Sel("error_missing_component", null, list(when("{}")), true),
            new Sel("error_missing_cases", ench, null, true),
            new Sel("error_case_without_model", ench, "[{\"when\":{}}]", true),
            new Sel("error_case_without_when", ench, "[{\"model\":" + EMPTY + "}]", true),
            new Sel("error_empty_when", ench, list(when("[]")), true),
            new Sel("error_duplicate", ench, list(when(sharp1), when(sharp1)), true),
            new Sel("error_duplicate_in_list", ench, list(when("[" + sharp1 + "," + sharp1 + "]")), true),
            new Sel("error_duplicate_unknown", ench, list(when(custom1), when(custom1)), true),
            new Sel("error_unknown_potion", "\"minecraft:potion_contents\"", list(when("{\"potion\":\"mcrs:unknown\"}")), true)
        ));
        for (DataComponentType<?> type : BuiltInRegistries.DATA_COMPONENT_TYPE) {
            if (type.isTransient()) {
                String id = BuiltInRegistries.DATA_COMPONENT_TYPE.getKey(type).toString();
                out.add(new Sel("error_transient " + id, "\"" + id + "\"", list(when("{}")), true));
            }
        }
        return out;
    }

    private static List<Stack> stacks() {
        String sword = "minecraft:diamond_sword";
        String potion = "minecraft:potion";
        return List.of(
            new Stack("sword", sword, "{}"),
            new Stack("sword_sharp1", sword, "{\"minecraft:enchantments\":{\"minecraft:sharpness\":1}}"),
            new Stack("sword_sharp3", sword, "{\"minecraft:enchantments\":{\"minecraft:sharpness\":3}}"),
            new Stack("sword_sharp1_fire1", sword, "{\"minecraft:enchantments\":{\"minecraft:fire_aspect\":1,\"minecraft:sharpness\":1}}"),
            new Stack("sword_custom1", sword, "{\"minecraft:enchantments\":{\"mcrs:custom\":1}}"),
            new Stack("sword_custom1_sharp1", sword, "{\"minecraft:enchantments\":{\"mcrs:custom\":1,\"minecraft:sharpness\":1}}"),
            new Stack("sword_no_enchantments", sword, "{\"!minecraft:enchantments\":{}}"),
            new Stack("sword_unbreakable", sword, "{\"minecraft:unbreakable\":{}}"),
            new Stack("sword_worn", sword, "{\"minecraft:damage\":1555}"),
            new Stack("sword_no_damage", sword, "{\"!minecraft:damage\":{}}"),
            new Stack("sword_name_red", sword, "{\"minecraft:custom_name\":{\"text\":\"x\",\"color\":\"red\"}}"),
            new Stack("sword_name_rgb", sword, "{\"minecraft:custom_name\":{\"text\":\"x\",\"color\":\"#FF5555\"}}"),
            new Stack("sword_name_string", sword, "{\"minecraft:custom_name\":\"x\"}"),
            new Stack("sword_lore_ab", sword, "{\"minecraft:lore\":[\"a\",\"b\"]}"),
            new Stack("sword_lore_a", sword, "{\"minecraft:lore\":[\"a\"]}"),
            new Stack("sword_lore_b", sword, "{\"minecraft:lore\":[\"b\"]}"),
            new Stack("sword_flag_byte", sword, "{\"minecraft:custom_data\":\"{flag:1b}\"}"),
            new Stack("sword_flag_int", sword, "{\"minecraft:custom_data\":\"{flag:1}\"}"),
            new Stack("potion_plain", potion, "{}"),
            new Stack("potion_healing", potion, "{\"minecraft:potion_contents\":{\"potion\":\"minecraft:healing\"}}"),
            new Stack("potion_no_contents", potion, "{\"!minecraft:potion_contents\":{}}"),
            new Stack("netherite_sword", "minecraft:netherite_sword", "{}"),
            new Stack("stick", "minecraft:stick", "{}")
        );
    }

    public static void main(final String[] args) {
        int status;
        try {
            SharedConstants.tryDetectVersion();
            Bootstrap.bootStrap();
            BuiltInClientRegistries.bootStrap();
            Path out = Path.of(args[0]);
            Files.createDirectories(out);
            run(out);
            status = 0;
        } catch (Throwable failure) {
            failure.printStackTrace();
            status = 1;
        }
        System.exit(status);
    }

    private static Load load(final Sel sel) {
        String file = "{\"model\":{\"type\":\"minecraft:select\",\"property\":\"minecraft:component\"," + sel.fields()
            + (sel.fallback() ? ",\"fallback\":" + EMPTY : "") + "}}";
        PlaceholderLookupProvider placeholders = new PlaceholderLookupProvider(
            ClientRegistryLayer.createRegistryAccess().compositeAccess()
        );
        DynamicOps<JsonElement> ops = placeholders.createSerializationContext(JsonOps.INSTANCE);
        DataResult<ClientItem> parsed = ClientItem.CODEC.parse(ops, JsonParser.parseString(file));
        if (parsed.error().isPresent()) {
            return new Load(null, null, parsed.error().get().message());
        }
        SelectItemModel.Unbaked model = (SelectItemModel.Unbaked)parsed.getOrThrow().model();
        RegistryContextSwapper swapper = placeholders.hasRegisteredPlaceholders() ? placeholders.createSwapper() : null;
        return new Load(model, swapper, null);
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static ItemModel bake(final Load load) {
        SelectItemModel.Unbaked unbaked = load.model();
        SelectItemModel.UnbakedSwitch<?, ?> switchModel = unbaked.unbakedSwitch();
        List<SelectItemModel.SwitchCase<Object>> cases = new ArrayList<>();
        int index = 0;
        for (SelectItemModel.SwitchCase<?> c : switchModel.cases()) {
            cases.add(new SelectItemModel.SwitchCase<>((List<Object>)c.values(), new Marker("case:" + index)));
            index++;
        }
        SelectItemModel.UnbakedSwitch tagged = new SelectItemModel.UnbakedSwitch(switchModel.property(), cases);
        Optional<ItemModel.Unbaked> fallback = unbaked.fallback().map(m -> new Marker("fallback"));
        SelectItemModel.Unbaked rebuilt = new SelectItemModel.Unbaked(unbaked.transformation(), tagged, fallback);
        ItemModel.BakingContext context = new ItemModel.BakingContext(
            null, null, null, null, new MissingItemModel(List.of(), null), load.swapper()
        );
        return rebuilt.bake(context, new Matrix4f());
    }

    private static Object field(final Class<?> owner, final String name, final Object target) throws Exception {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        return field.get(target);
    }

    private static void set(final Class<?> owner, final String name, final Object target, final Object value) throws Exception {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        field.set(target, value);
    }

    private static ClientLevel level(final sun.misc.Unsafe unsafe, final RegistryAccess access) throws Exception {
        ClientLevel level = (ClientLevel)unsafe.allocateInstance(ClientLevel.class);
        ClientPacketListener connection = (ClientPacketListener)unsafe.allocateInstance(ClientPacketListener.class);
        set(ClientPacketListener.class, "cacheSlots", connection, new ArrayList<>());
        set(ClientLevel.class, "connection", level, connection);
        set(Level.class, "registryAccess", level, access);
        return level;
    }

    private static RegistryAccess buildWorld(final List<PackResources> packs) {
        try (MultiPackResourceManager resources = new MultiPackResourceManager(PackType.SERVER_DATA, packs)) {
            LayeredRegistryAccess<RegistryLayer> initial = RegistryLayer.createRegistryAccess();
            List<Registry.PendingTags<?>> staticTags = TagLoader.loadTagsForExistingRegistries(
                resources, initial.getLayer(RegistryLayer.STATIC)
            );
            RegistryAccess.Frozen worldContext = initial.getAccessForLoading(RegistryLayer.WORLD);
            List<HolderLookup.RegistryLookup<?>> worldLookups = TagLoader.buildUpdatedLookups(worldContext, staticTags);
            RegistryAccess.Frozen world = RegistryDataLoader.load(
                resources, worldLookups, RegistryDataLoader.WORLD_REGISTRIES, Util.backgroundExecutor()
            ).join();
            LayeredRegistryAccess<RegistryLayer> layers = initial.replaceFrom(RegistryLayer.WORLD, world);
            ReloadableServerRegistries.LoadResult reloaded = ReloadableServerRegistries.reload(
                layers, staticTags, resources, Util.backgroundExecutor()
            ).join();
            PENDING.add(staticTags);
            return reloaded.layers().compositeAccess();
        }
    }

    private static final List<List<Registry.PendingTags<?>>> PENDING = new ArrayList<>();

    private static String label(final ItemModel chosen) {
        if (chosen instanceof Marker marker) {
            return marker.label;
        }
        return chosen instanceof MissingItemModel ? "missing_model" : "other";
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static JsonObject evaluate(
        final ItemModel baked, final List<Stack> inputs, final List<ItemStack> stacks, final ClientLevel level
    ) throws Exception {
        SelectItemModelProperty property = (SelectItemModelProperty)field(SelectItemModel.class, "property", baked);
        SelectItemModel.ModelSelector selector = (SelectItemModel.ModelSelector)field(SelectItemModel.class, "models", baked);
        JsonObject result = new JsonObject();
        for (int i = 0; i < inputs.size(); i++) {
            if (stacks.get(i) == null) {
                continue;
            }
            Object value = property.get(stacks.get(i), level, null, 0, ItemDisplayContext.GUI);
            String chosen = label(selector.get(value, level));
            result.addProperty(inputs.get(i).name(), (value == null ? "absent:" : "") + chosen);
        }
        return result;
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static JsonArray keptValues(final Load load, final RegistryAccess access) {
        JsonArray out = new JsonArray();
        SelectItemModel.UnbakedSwitch<?, ?> switchModel = load.model().unbakedSwitch();
        SelectItemModelProperty property = switchModel.property();
        int caseIndex = 0;
        for (SelectItemModel.SwitchCase<?> c : switchModel.cases()) {
            for (Object value : c.values()) {
                boolean kept = load.swapper() == null
                    || load.swapper().swapTo((Codec)property.valueCodec(), value, access).result().isPresent();
                out.add("case:" + caseIndex + (kept ? " kept" : " dropped"));
            }
            caseIndex++;
        }
        return out;
    }

    private static void run(final Path out) throws Exception {
        Path extra = Files.createTempDirectory("imd-sel-pack");
        Files.createDirectories(extra.resolve("data/mcrs/enchantment"));
        Files.writeString(extra.resolve("pack.mcmeta"), "{\"pack\":{\"description\":\"x\",\"min_format\":[100,0],\"max_format\":[100,0]}}");
        Files.writeString(extra.resolve("data/mcrs/enchantment/custom.json"), CUSTOM_ENCHANTMENT);

        List<Sel> files = files();
        List<Load> atStart = new ArrayList<>();
        for (Sel sel : files) {
            atStart.add(load(sel));
        }

        PackResources vanilla = ServerPacksSource.createVanillaPackSource().fullResources();
        PackResources extraPack = new PathPackResources(
            new PackLocationInfo("extra", net.minecraft.network.chat.Component.literal("extra"), PackSource.BUILT_IN, Optional.empty()), extra
        );
        RegistryAccess accessA = buildWorld(List.of(vanilla));
        RegistryAccess accessB = buildWorld(List.of(vanilla, extraPack));
        PENDING.getFirst().forEach(Registry.PendingTags::apply);
        BuiltInRegistries.DATA_COMPONENT_INITIALIZERS.build(accessA).forEach(DataComponentInitializers.PendingComponents::apply);
        List<World> worlds = List.of(new World("A", accessA), new World("B", accessB));

        java.lang.reflect.Field unsafeField = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        unsafeField.setAccessible(true);
        sun.misc.Unsafe unsafe = (sun.misc.Unsafe)unsafeField.get(null);

        List<Stack> inputs = stacks();
        JsonArray stackOut = new JsonArray();
        List<List<ItemStack>> stacksByWorld = new ArrayList<>();
        for (World world : worlds) {
            List<ItemStack> built = new ArrayList<>();
            for (Stack input : inputs) {
                ItemStack stack = new ItemStack(BuiltInRegistries.ITEM.getValue(Identifier.parse(input.item())));
                DataResult<DataComponentPatch> patch = DataComponentPatch.CODEC
                    .parse(world.access().createSerializationContext(JsonOps.INSTANCE), JsonParser.parseString(input.patch()));
                boolean skipped = world.name().equals("B") && input.name().equals("netherite_sword");
                if (patch.result().isPresent() && !skipped) {
                    stack.applyComponents(patch.result().get());
                    built.add(stack);
                } else {
                    built.add(null);
                }
            }
            stacksByWorld.add(built);
        }
        for (int i = 0; i < inputs.size(); i++) {
            JsonObject entry = new JsonObject();
            entry.addProperty("name", inputs.get(i).name());
            entry.addProperty("item", inputs.get(i).item());
            entry.add("patch", JsonParser.parseString(inputs.get(i).patch()));
            JsonArray existsIn = new JsonArray();
            for (int w = 0; w < worlds.size(); w++) {
                if (stacksByWorld.get(w).get(i) != null) {
                    existsIn.add(worlds.get(w).name());
                }
            }
            entry.add("exists_in", existsIn);
            stackOut.add(entry);
        }

        JsonArray transients = new JsonArray();
        for (DataComponentType<?> type : BuiltInRegistries.DATA_COMPONENT_TYPE) {
            if (type.isTransient()) {
                transients.add(BuiltInRegistries.DATA_COMPONENT_TYPE.getKey(type).toString());
            }
        }

        JsonArray fileOut = new JsonArray();
        for (int f = 0; f < files.size(); f++) {
            Sel sel = files.get(f);
            Load start = atStart.get(f);
            Load afterTags = load(sel);
            JsonObject entry = new JsonObject();
            entry.addProperty("name", sel.name());
            entry.add("fields", JsonParser.parseString("{" + sel.fields() + "}"));
            entry.addProperty("fallback", sel.fallback());
            entry.addProperty("load_at_start", start.error() == null ? "ok" : "error");
            entry.addProperty("load_after_tags", afterTags.error() == null ? "ok" : "error");
            Load used = start.error() == null ? start : afterTags;
            if (used.error() != null) {
                fileOut.add(entry);
                continue;
            }
            entry.addProperty("has_swapper", used.swapper() != null);
            ItemModel baked = bake(used);
            JsonObject results = new JsonObject();
            JsonObject kept = new JsonObject();
            int[] order = {0, 1, 0};
            String[] names = {"A", "B", "A_again"};
            for (int k = 0; k < order.length; k++) {
                World world = worlds.get(order[k]);
                ClientLevel level = level(unsafe, world.access());
                results.add(names[k], evaluate(baked, inputs, stacksByWorld.get(order[k]), level));
                if (k < 2) {
                    kept.add(names[k], keptValues(used, world.access()));
                }
            }
            results.add("no_world", evaluate(baked, inputs, stacksByWorld.get(0), null));
            entry.add("kept", kept);
            entry.add("results", results);
            fileOut.add(entry);
        }

        JsonObject root = new JsonObject();
        root.add("transient_components", transients);
        root.add("stacks", stackOut);
        root.add("files", fileOut);
        Files.writeString(out.resolve("item-model-select.json"), GSON.toJson(root) + "\n", StandardCharsets.UTF_8);
    }
}
