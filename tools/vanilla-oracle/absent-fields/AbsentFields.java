package mcrs.noregistry;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import com.mojang.serialization.JsonOps;
import com.mojang.serialization.Lifecycle;
import com.mojang.serialization.MapLike;
import io.netty.buffer.ByteBufUtil;
import io.netty.buffer.Unpooled;
import java.io.FileOutputStream;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.stream.Stream;
import net.minecraft.SharedConstants;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.MappedRegistry;
import net.minecraft.core.RegistrationInfo;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.resources.DelegatingOps;
import net.minecraft.server.Bootstrap;

@SuppressWarnings({"unchecked", "rawtypes"})
public final class AbsentFields {
    private AbsentFields() {}

    static final class Recording extends DelegatingOps<Tag> {
        final Map<Tag, String> paths = new IdentityHashMap<>();
        final Map<String, TreeSet<String>> asked = new TreeMap<>();

        Recording() {
            super(NbtOps.INSTANCE);
        }

        void place(final Tag tag, final String path) {
            this.delegate.getMapValues(tag).result().ifPresentOrElse(
                pairs -> {
                    this.paths.put(tag, path);
                    this.asked.put(path, new TreeSet<>());
                    pairs.forEach(pair -> this.place(pair.getSecond(), path + "/" + this.delegate.getStringValue(pair.getFirst()).getOrThrow()));
                },
                () -> this.delegate.getStream(tag).result().ifPresent(items -> {
                    int index = 0;
                    for (Tag item : (Iterable<Tag>) items::iterator) {
                        this.place(item, path + "/" + index++);
                    }
                })
            );
        }

        @Override
        public DataResult<MapLike<Tag>> getMap(final Tag input) {
            String path = this.paths.get(input);
            TreeSet<String> keys = path == null ? new TreeSet<>() : this.asked.get(path);
            return this.delegate.getMap(input).map(map -> new MapLike<>() {
                @Override
                public Tag get(final Tag key) {
                    return map.get(key);
                }

                @Override
                public Tag get(final String key) {
                    keys.add(key);
                    return map.get(key);
                }

                @Override
                public Stream<com.mojang.datafixers.util.Pair<Tag, Tag>> entries() {
                    return map.entries();
                }
            });
        }
    }

    public static void main(final String[] args) throws Throwable {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        RegistryAccess access = access();
        Map<String, DataComponentType> types = new TreeMap<>();
        for (DataComponentType type : BuiltInRegistries.DATA_COMPONENT_TYPE) {
            types.put(BuiltInRegistries.DATA_COMPONENT_TYPE.getKey(type).toString(), type);
        }
        JsonArray groups = JsonParser.parseString(Files.readString(Path.of(args[1]))).getAsJsonArray();
        try (PrintStream out = new PrintStream(new FileOutputStream(args[2]), false, StandardCharsets.UTF_8)) {
            for (JsonElement element : groups) {
                out.println(group(element.getAsJsonObject(), types, access));
            }
        }
        System.exit(0);
    }

    private static JsonObject group(final JsonObject group, final Map<String, DataComponentType> types, final RegistryAccess access) {
        DataComponentType type = types.get(group.get("type").getAsString());
        JsonObject result = new JsonObject();
        JsonArray rows = new JsonArray();
        result.add("rows", rows);
        List<Object> values = new ArrayList<>();
        for (JsonElement input : group.getAsJsonArray("values")) {
            JsonObject row = new JsonObject();
            rows.add(row);
            Object value = null;
            try {
                Recording recording = new Recording();
                Tag tag = JsonOps.INSTANCE.convertTo(NbtOps.INSTANCE, input);
                if (values.isEmpty()) {
                    recording.place(tag, "");
                }
                DynamicOps<Tag> ops = access.createSerializationContext(recording);
                Codec codec = type.codec();
                value = ((DataResult) codec.parse(ops, tag)).getOrThrow();
                row.addProperty("text", String.valueOf(value));
                row.addProperty("nbt", ((DataResult) codec.encodeStart(ops, value)).getOrThrow().toString());
                if (values.isEmpty()) {
                    JsonObject asked = new JsonObject();
                    recording.asked.forEach((path, keys) -> {
                        JsonArray list = new JsonArray();
                        keys.forEach(list::add);
                        asked.add(path, list);
                    });
                    result.add("asked", asked);
                }
                for (int index = 0; index < values.size(); index++) {
                    if (value.equals(values.get(index))) {
                        row.addProperty("same", index);
                        break;
                    }
                }
            } catch (Throwable failure) {
                row.addProperty(value == null ? "error" : "no_saved_form", message(failure));
            }
            if (value != null) {
                try {
                    RegistryFriendlyByteBuf buffer = new RegistryFriendlyByteBuf(Unpooled.buffer(), access);
                    type.streamCodec().encode(buffer, value);
                    row.addProperty("wire", ByteBufUtil.hexDump(buffer));
                } catch (Throwable failure) {
                    row.addProperty("no_wire_form", message(failure));
                }
            }
            values.add(value == null ? new Object() : value);
        }
        return result;
    }

    private static String message(final Throwable failure) {
        Throwable root = failure;
        while (root.getCause() != null) {
            root = root.getCause();
        }
        return String.valueOf(root.getMessage() == null ? root : root.getMessage());
    }

    private static RegistryAccess access() throws Exception {
        List<Registry<?>> registries = new ArrayList<>();
        for (Registry<?> registry : BuiltInRegistries.REGISTRY) {
            registries.add(registry);
        }
        lookup().listRegistries().filter(registry -> !registry.key().toString().contains("worldgen/")).filter(registry -> registries.stream().noneMatch(held -> held.key().equals(registry.key()))).toList()
            .forEach(registry -> registries.add(copy(registry)));
        return new RegistryAccess.ImmutableRegistryAccess(registries);
    }

    private static <T> Registry<T> copy(final HolderLookup.RegistryLookup<T> lookup) {
        MappedRegistry<T> registry = new MappedRegistry<>((net.minecraft.resources.ResourceKey) lookup.key(), Lifecycle.stable());
        for (Holder.Reference<T> entry : (Iterable<Holder.Reference<T>>) lookup.listElements()::iterator) {
            registry.register(entry.key(), entry.value(), RegistrationInfo.BUILT_IN);
        }
        return registry;
    }

    private static HolderLookup.Provider lookup() throws Exception {
        Class<?> vanilla = Class.forName("net.minecraft.data.registries.VanillaRegistries");
        for (String name : new String[] {"createLookup", "createWorldLookup"}) {
            try {
                return (HolderLookup.Provider) vanilla.getMethod(name).invoke(null);
            } catch (NoSuchMethodException absent) {
                continue;
            }
        }
        throw new IllegalStateException("no lookup of the vanilla registries");
    }
}
