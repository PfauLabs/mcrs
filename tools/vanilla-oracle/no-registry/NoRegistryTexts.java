package mcrs.noregistry;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.JsonPrimitive;
import com.mojang.serialization.JsonOps;
import io.netty.buffer.Unpooled;
import java.io.PrintStream;
import java.io.FileOutputStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Optional;
import java.util.stream.Stream;
import net.minecraft.SharedConstants;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.HolderSet;
import net.minecraft.core.Registry;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.network.chat.HoverEvent;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.common.ClientboundDisconnectPacket;
import net.minecraft.network.protocol.login.ClientboundLoginDisconnectPacket;
import net.minecraft.resources.RegistryOps;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.tags.TagKey;

@SuppressWarnings({"unchecked", "rawtypes"})
public final class NoRegistryTexts {
    private NoRegistryTexts() {}

    interface Action {
        void run() throws Throwable;
    }

    public static void main(final String[] args) throws Throwable {
        boolean stringTexts = args[0].equals("1.21.4");
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        RegistryOps<Tag> registries = anyTag(lookup()).createSerializationContext(NbtOps.INSTANCE);
        JsonArray rows = JsonParser.parseString(Files.readString(Path.of(args[1]))).getAsJsonObject().getAsJsonArray("values");
        try (PrintStream out = new PrintStream(new FileOutputStream(args[2]), false, StandardCharsets.UTF_8)) {
            for (JsonElement element : rows) {
                JsonObject row = element.getAsJsonObject();
                if (!row.has("input")) {
                    continue;
                }
                JsonObject result = new JsonObject();
                String kind = row.get("kind").getAsString();
                result.addProperty("kind", kind);
                result.addProperty("input", row.get("input").getAsString());
                JsonElement value = JsonParser.parseString(row.get("input").getAsString());
                if (kind.equals("dialog")) {
                    dialog(result, value, registries);
                } else {
                    JsonElement text = kind.equals("text") ? value : hover(kind, value, stringTexts);
                    Tag tag = JsonOps.INSTANCE.convertTo(NbtOps.INSTANCE, text);
                    result.addProperty("registries", attempt(() -> ComponentSerialization.CODEC.parse(registries, tag).getOrThrow()));
                    result.addProperty("nbt", attempt(() -> decode(ClientboundDisconnectPacket.STREAM_CODEC, buffer -> buffer.writeNbt(tag))));
                    result.addProperty("json", attempt(() -> decode(
                        ClientboundLoginDisconnectPacket.STREAM_CODEC, buffer -> buffer.writeUtf(text.toString(), 262144)
                    )));
                    result.addProperty("send", attempt(() -> {
                        Component sent = ComponentSerialization.CODEC.parse(registries, tag).getOrThrow();
                        ClientboundDisconnectPacket.STREAM_CODEC.encode(new FriendlyByteBuf(Unpooled.buffer()), new ClientboundDisconnectPacket(sent));
                    }));
                    result.addProperty("tooltip", attempt(() -> tooltip(ComponentSerialization.CODEC.parse(registries, tag).getOrThrow())));
                }
                out.println(result);
            }
        }
        System.exit(0);
    }

    private static void dialog(final JsonObject result, final JsonElement value, final RegistryOps<Tag> registries) throws Throwable {
        Tag tag = JsonOps.INSTANCE.convertTo(NbtOps.INSTANCE, value);
        Class<?> dialog;
        Class<?> packet;
        try {
            dialog = Class.forName("net.minecraft.server.dialog.Dialog");
            packet = Class.forName("net.minecraft.network.protocol.common.ClientboundShowDialogPacket");
        } catch (ClassNotFoundException absent) {
            result.addProperty("nbt", "no dialogs");
            return;
        }
        com.mojang.serialization.Codec codec = (com.mojang.serialization.Codec) dialog.getField("DIRECT_CODEC").get(null);
        Field stream = packet.getField("CONTEXT_FREE_STREAM_CODEC");
        result.addProperty("registries", attempt(() -> codec.parse(registries, tag).getOrThrow()));
        result.addProperty("nbt", attempt(() -> decode((StreamCodec) stream.get(null), buffer -> buffer.writeNbt(tag))));
    }

    private static JsonObject hover(final String kind, final JsonElement value, final boolean stringTexts) {
        JsonObject components = new JsonObject();
        components.add(kind.contains(":") || kind.startsWith("!") ? kind : "minecraft:" + kind, stringTexts ? strings(kind, value) : value);
        JsonObject item = new JsonObject();
        item.addProperty("id", "minecraft:stone");
        item.add("components", components);
        JsonObject text = new JsonObject();
        text.addProperty("text", "h");
        if (stringTexts) {
            JsonObject event = new JsonObject();
            event.addProperty("action", "show_item");
            event.add("contents", item);
            text.add("hoverEvent", event);
        } else {
            item.addProperty("action", "show_item");
            text.add("hover_event", item);
        }
        return text;
    }

    private static JsonElement strings(final String kind, final JsonElement value) {
        if (kind.equals("custom_name") || kind.equals("item_name")) {
            return new JsonPrimitive(value.toString());
        }
        if (kind.equals("lore")) {
            JsonArray lines = new JsonArray();
            value.getAsJsonArray().forEach(line -> lines.add(line.toString()));
            return lines;
        }
        return value;
    }

    private static Object decode(final StreamCodec codec, final java.util.function.Consumer<FriendlyByteBuf> body) {
        FriendlyByteBuf buffer = new FriendlyByteBuf(Unpooled.buffer());
        body.accept(buffer);
        return codec.decode(buffer);
    }

    private static void tooltip(final Component text) throws Throwable {
        HoverEvent event = text.getStyle().getHoverEvent();
        if (event == null) {
            return;
        }
        Object item;
        try {
            Method accessor = event.getClass().getMethod("item");
            accessor.setAccessible(true);
            item = accessor.invoke(event);
        } catch (NoSuchMethodException other) {
            return;
        }
        try {
            item.getClass().getMethod("create").invoke(item);
        } catch (NoSuchMethodException stack) {
            return;
        }
    }

    private static String attempt(final Action action) {
        try {
            action.run();
            return "ok";
        } catch (Throwable failure) {
            Throwable root = failure;
            while (root.getCause() != null) {
                root = root.getCause();
            }
            String message = String.valueOf(root.getMessage());
            return message.length() > 200 ? message.substring(0, 200) : message;
        }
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

    private static HolderLookup.Provider anyTag(final HolderLookup.Provider parent) {
        return HolderLookup.Provider.create((Stream) parent.listRegistries().map(registry -> new AnyTag(registry)));
    }

    private static final class AnyTag<T> implements HolderLookup.RegistryLookup.Delegate<T> {
        private final HolderLookup.RegistryLookup<T> parent;

        AnyTag(final HolderLookup.RegistryLookup<T> parent) {
            this.parent = parent;
        }

        @Override
        public HolderLookup.RegistryLookup<T> parent() {
            return this.parent;
        }

        @Override
        public Optional<HolderSet.Named<T>> get(final TagKey<T> tag) {
            return Optional.of(HolderSet.emptyNamed(this.parent, tag));
        }
    }
}
