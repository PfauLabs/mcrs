package mcrs.data;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import com.mojang.serialization.JsonOps;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.SharedConstants;
import net.minecraft.client.core.registries.BuiltInClientRegistries;
import net.minecraft.client.multiplayer.ClientRegistryLayer;
import net.minecraft.client.renderer.item.ClientItem;
import net.minecraft.client.renderer.item.ConditionalItemModel;
import net.minecraft.client.renderer.item.properties.conditional.ConditionalItemModelProperty;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponentInitializers;
import net.minecraft.core.component.DataComponentPatch;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.ReloadableServerRegistries;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagLoader;
import net.minecraft.util.PlaceholderLookupProvider;
import net.minecraft.util.RegistryContextSwapper;
import net.minecraft.util.Util;
import net.minecraft.world.item.ItemDisplayContext;
import net.minecraft.world.item.ItemStack;

public final class ItemModelComponentOracle {
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().serializeNulls().disableHtmlEscaping().create();

    private record Stack(String name, String item, String patch) {}

    private record Condition(String name, String fields) {}

    private record Load(ConditionalItemModelProperty property, RegistryContextSwapper swapper, String error) {}

    private ItemModelComponentOracle() {}

    private static List<Stack> stacks() {
        return List.of(
            new Stack("stick", "minecraft:stick", "{}"),
            new Stack("sword", "minecraft:diamond_sword", "{}"),
            new Stack("sword_worn", "minecraft:diamond_sword", "{\"minecraft:damage\":1555}"),
            new Stack("sword_no_damage", "minecraft:diamond_sword", "{\"!minecraft:damage\":{}}"),
            new Stack("sword_sharpness_3", "minecraft:diamond_sword", "{\"minecraft:enchantments\":{\"minecraft:sharpness\":3}}"),
            new Stack("sword_sharpness_1", "minecraft:diamond_sword", "{\"minecraft:enchantments\":{\"minecraft:sharpness\":1}}"),
            new Stack("sword_binding_curse", "minecraft:diamond_sword", "{\"minecraft:enchantments\":{\"minecraft:binding_curse\":1}}"),
            new Stack("stick_flag", "minecraft:stick", "{\"minecraft:custom_data\":\"{flag:1b}\"}"),
            new Stack("helmet_dyed", "minecraft:leather_helmet", "{\"minecraft:dyed_color\":255}"),
            new Stack("potion_healing", "minecraft:potion", "{\"minecraft:potion_contents\":{\"potion\":\"minecraft:healing\"}}"),
            new Stack("chest_sword", "minecraft:chest", "{\"minecraft:container\":[{\"slot\":0,\"item\":{\"id\":\"minecraft:diamond_sword\"}}]}")
        );
    }

    private static List<Condition> conditions() {
        return List.of(
            new Condition("damage_durability_max_10", "\"predicate\":\"minecraft:damage\",\"value\":{\"durability\":{\"max\":10}}"),
            new Condition("damage_empty", "\"predicate\":\"minecraft:damage\",\"value\":{}"),
            new Condition("sharpness_min_2", "\"predicate\":\"minecraft:enchantments\",\"value\":[{\"enchantments\":\"minecraft:sharpness\",\"levels\":{\"min\":2}}]"),
            new Condition("curse_tag", "\"predicate\":\"minecraft:enchantments\",\"value\":[{\"enchantments\":\"#minecraft:curse\"}]"),
            new Condition("unknown_enchantment", "\"predicate\":\"minecraft:enchantments\",\"value\":[{\"enchantments\":\"mcrs:unknown\"}]"),
            new Condition("unknown_enchantment_tag", "\"predicate\":\"minecraft:enchantments\",\"value\":[{\"enchantments\":\"#mcrs:unknown\"}]"),
            new Condition("sharpness_or_unknown", "\"predicate\":\"minecraft:enchantments\",\"value\":[{\"enchantments\":[\"minecraft:sharpness\",\"mcrs:unknown\"]}]"),
            new Condition("custom_data_flag", "\"predicate\":\"minecraft:custom_data\",\"value\":\"{flag:1b}\""),
            new Condition("custom_data_empty", "\"predicate\":\"minecraft:custom_data\",\"value\":{}"),
            new Condition("dyed_color_any", "\"predicate\":\"minecraft:dyed_color\",\"value\":{}"),
            new Condition("dyed_color_any_extra", "\"predicate\":\"minecraft:dyed_color\",\"value\":{\"rgb\":5}"),
            new Condition("potion_healing", "\"predicate\":\"minecraft:potion_contents\",\"value\":{\"potions\":\"minecraft:healing\"}"),
            new Condition("container_sword", "\"predicate\":\"minecraft:container\",\"value\":{\"items\":{\"contains\":[{\"items\":\"minecraft:diamond_sword\"}]}}"),
            new Condition("container_sword_tag", "\"predicate\":\"minecraft:container\",\"value\":{\"items\":{\"contains\":[{\"items\":\"#minecraft:swords\"}]}}"),
            new Condition("container_unknown_tag", "\"predicate\":\"minecraft:container\",\"value\":{\"items\":{\"contains\":[{\"items\":\"#mcrs:unknown\"}]}}"),
            new Condition("error_unknown_item", "\"predicate\":\"minecraft:container\",\"value\":{\"items\":{\"contains\":[{\"items\":\"mcrs:unknown\"}]}}"),
            new Condition("error_unknown_key", "\"predicate\":\"mcrs:unknown\",\"value\":{}"),
            new Condition("error_no_value", "\"predicate\":\"minecraft:damage\""),
            new Condition("error_no_predicate", "\"value\":{}"),
            new Condition("error_component_value_true", "\"predicate\":\"minecraft:dyed_color\",\"value\":true"),
            new Condition("error_unknown_potion", "\"predicate\":\"minecraft:potion_contents\",\"value\":{\"potions\":\"mcrs:unknown\"}"),
            new Condition("error_bad_bounds", "\"predicate\":\"minecraft:damage\",\"value\":{\"durability\":\"x\"}")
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

    private static void run(final Path out) throws Exception {
        List<Condition> conditions = conditions();
        List<Load> atStart = new ArrayList<>();
        for (Condition condition : conditions) {
            atStart.add(load(condition));
        }

        try (MultiPackResourceManager resources = new MultiPackResourceManager(
            PackType.SERVER_DATA, List.of(ServerPacksSource.createVanillaPackSource().fullResources())
        )) {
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
            staticTags.forEach(Registry.PendingTags::apply);
            RegistryAccess access = reloaded.layers().compositeAccess();
            BuiltInRegistries.DATA_COMPONENT_INITIALIZERS.build(access).forEach(DataComponentInitializers.PendingComponents::apply);
            HolderLookup.Provider lookup = reloaded.lookupWithUpdatedTags();

            JsonArray stackOut = new JsonArray();
            List<ItemStack> stacks = new ArrayList<>();
            for (Stack input : stacks()) {
                ItemStack stack = new ItemStack(BuiltInRegistries.ITEM.getValue(Identifier.parse(input.item())));
                DataComponentPatch patch = DataComponentPatch.CODEC
                    .parse(lookup.createSerializationContext(JsonOps.INSTANCE), JsonParser.parseString(input.patch()))
                    .getOrThrow();
                stack.applyComponents(patch);
                stacks.add(stack);
                JsonObject entry = new JsonObject();
                entry.addProperty("name", input.name());
                entry.addProperty("item", input.item());
                entry.add("patch", JsonParser.parseString(input.patch()));
                stackOut.add(entry);
            }

            JsonArray conditionOut = new JsonArray();
            for (int i = 0; i < conditions.size(); i++) {
                Condition condition = conditions.get(i);
                Load start = atStart.get(i);
                Load afterTags = load(condition);
                JsonObject entry = new JsonObject();
                entry.addProperty("name", condition.name());
                entry.add("fields", JsonParser.parseString("{" + condition.fields() + "}"));
                entry.addProperty("load_at_start", start.error() == null ? "ok" : "error");
                entry.addProperty("load_after_tags", afterTags.error() == null ? "ok" : "error");
                Load used = start.error() == null ? start : afterTags;
                if (used.error() != null) {
                    conditionOut.add(entry);
                    continue;
                }
                ConditionalItemModelProperty property = used.property();
                String worldLookup = "none";
                if (used.swapper() != null) {
                    DataResult<ConditionalItemModelProperty> swapped = swap(used.swapper(), property, lookup);
                    if (swapped.result().isPresent()) {
                        property = swapped.result().get();
                        worldLookup = "ok";
                    } else {
                        worldLookup = "failed";
                    }
                }
                entry.addProperty("world_lookup", worldLookup);
                JsonArray trueFor = new JsonArray();
                JsonArray failedFor = new JsonArray();
                List<Stack> inputs = stacks();
                for (int s = 0; s < stacks.size(); s++) {
                    try {
                        if (property.get(stacks.get(s), null, null, 0, ItemDisplayContext.GUI)) {
                            trueFor.add(inputs.get(s).name());
                        }
                    } catch (RuntimeException failure) {
                        failedFor.add(inputs.get(s).name());
                    }
                }
                entry.add("true_for", trueFor);
                entry.add("error_for", failedFor);
                conditionOut.add(entry);
            }

            JsonObject root = new JsonObject();
            root.add("stacks", stackOut);
            root.add("conditions", conditionOut);
            Files.writeString(out.resolve("item-model-component.json"), GSON.toJson(root) + "\n", StandardCharsets.UTF_8);
        }
    }

    @SuppressWarnings("unchecked")
    private static DataResult<ConditionalItemModelProperty> swap(
        final RegistryContextSwapper swapper, final ConditionalItemModelProperty property, final HolderLookup.Provider lookup
    ) {
        return swapper.swapTo(
            (com.mojang.serialization.Codec<ConditionalItemModelProperty>)(Object)property.type().codec(), property, lookup
        );
    }

    private static Load load(final Condition condition) {
        JsonElement file = JsonParser.parseString(
            "{\"model\":{\"type\":\"minecraft:condition\",\"property\":\"minecraft:component\"," + condition.fields()
                + ",\"on_true\":{\"type\":\"minecraft:model\",\"model\":\"minecraft:item/stick\"}"
                + ",\"on_false\":{\"type\":\"minecraft:model\",\"model\":\"minecraft:item/apple\"}}}"
        );
        PlaceholderLookupProvider placeholders = new PlaceholderLookupProvider(
            ClientRegistryLayer.createRegistryAccess().compositeAccess()
        );
        DynamicOps<JsonElement> ops = placeholders.createSerializationContext(JsonOps.INSTANCE);
        DataResult<ClientItem> parsed = ClientItem.CODEC.parse(ops, file);
        if (parsed.error().isPresent()) {
            return new Load(null, null, parsed.error().get().message());
        }
        ConditionalItemModel.Unbaked model = (ConditionalItemModel.Unbaked)parsed.getOrThrow().model();
        RegistryContextSwapper swapper = placeholders.hasRegisteredPlaceholders() ? placeholders.createSwapper() : null;
        return new Load(model.property(), swapper, null);
    }
}
