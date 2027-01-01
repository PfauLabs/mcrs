package mcrs.data;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.stream.JsonWriter;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.serialization.Codec;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.ByteBufUtil;
import io.netty.buffer.Unpooled;
import io.netty.handler.codec.DecoderException;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.commands.arguments.NbtPathArgument;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.NbtAccounter;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.NbtUtils;
import net.minecraft.nbt.NumericTag;
import net.minecraft.nbt.StringTag;
import net.minecraft.nbt.Tag;
import net.minecraft.nbt.TagParser;
import net.minecraft.nbt.visitors.SkipAll;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.VarInt;
import net.minecraft.network.VarLong;
import net.minecraft.network.codec.ByteBufCodecs;

final class NbtBinaryGoldens {
    private static final TagParser<Tag> PARSER = TagParser.create(NbtOps.INSTANCE);

    private NbtBinaryGoldens() {}

    @FunctionalInterface
    private interface Row {
        void write(JsonObject row, JsonWriter out) throws Exception;
    }

    static void binary(final Path current, final Path output) throws Exception {
        JsonObject in = JsonParser.parseString(Files.readString(current, StandardCharsets.UTF_8)).getAsJsonObject();

        CodecGoldens.writeJson(output, "  ", true, out -> {
            out.beginObject();
            rows(in, "network", out, NbtBinaryGoldens::network, "input", "zeros", "suffix");
            rows(in, "saved", out, NbtBinaryGoldens::saved, "input", "zeros", "suffix");
            rows(in, "numbers", out, NbtBinaryGoldens::numbers, "input");
            rows(in, "sequences", out, NbtBinaryGoldens::sequences, "input");
            rows(in, "comparisons", out, NbtBinaryGoldens::comparison, "left", "right");
            rows(in, "removals", out, NbtBinaryGoldens::removal, "path", "tag");
            rows(in, "sets", out, NbtBinaryGoldens::set, "path", "tag", "value");
            rows(in, "long_strings", out, NbtBinaryGoldens::longString, "text", "repeat");
            rows(in, "wire_strings", out, NbtBinaryGoldens::wireString, "input", "zeros", "suffix", "max");
            rows(in, "wire_string_writes", out, NbtBinaryGoldens::wireStringWrite, "units");
            rows(in, "var_ints", out, (row, writer) -> integer(row, writer, VarInt::read, value -> value), "input");
            rows(in, "var_longs", out, (row, writer) -> integer(row, writer, VarLong::read, value -> value), "input");
            out.endObject();
        });
    }

    private static void rows(
        final JsonObject in, final String group, final JsonWriter out, final Row row, final String... inputs
    ) throws Exception {
        out.name(group).beginArray();
        for (JsonElement element : in.getAsJsonArray(group)) {
            JsonObject given = element.getAsJsonObject();
            out.beginObject();
            out.name("name").value(given.get("name").getAsString());
            for (String input : inputs) {
                if (given.has(input)) {
                    out.name(input);
                    if (given.getAsJsonPrimitive(input).isNumber()) {
                        out.value(given.get(input).getAsLong());
                    } else {
                        out.value(given.get(input).getAsString());
                    }
                }
            }
            row.write(given, out);
            out.endObject();
        }
        out.endArray();
    }

    private static byte[] input(final JsonObject row) {
        byte[] head = CodecGoldens.HEX.parseHex(row.get("input").getAsString());
        if (!row.has("zeros")) {
            return head;
        }
        byte[] tail = CodecGoldens.HEX.parseHex(row.get("suffix").getAsString());
        int zeros = row.get("zeros").getAsInt();
        byte[] whole = new byte[head.length + zeros + tail.length];
        System.arraycopy(head, 0, whole, 0, head.length);
        System.arraycopy(tail, 0, whole, head.length + zeros, tail.length);
        return whole;
    }

    private static void network(final JsonObject row, final JsonWriter out) throws IOException {
        ByteBuf buffer = Unpooled.wrappedBuffer(input(row));
        NbtAccounter accounter = NbtAccounter.defaultQuota();
        Tag tag;
        try {
            tag = FriendlyByteBuf.readNbt(buffer, accounter);
        } catch (RuntimeException refused) {
            out.name("result").value("refused");
            return;
        }
        out.name("result").value(tag == null ? "absent" : "accepted");
        out.name("rest").value(buffer.readableBytes());
        out.name("charge").value(accounter.getUsage());
        if (!row.has("zeros")) {
            ByteBuf written = Unpooled.buffer();
            FriendlyByteBuf.writeNbt(written, tag);
            out.name("written").value(ByteBufUtil.hexDump(written));
            if (tag instanceof StringTag(String value)) {
                out.name("units").value(units(value));
            }
        }
    }

    private static void saved(final JsonObject row, final JsonWriter out) throws IOException {
        byte[] bytes = input(row);
        DataInputStream kept = new DataInputStream(new ByteArrayInputStream(bytes));
        try {
            CompoundTag tag = NbtIo.read(kept);
            ByteArrayOutputStream written = new ByteArrayOutputStream();
            NbtIo.write(tag, new DataOutputStream(written));
            out.name("result").value("accepted");
            out.name("rest").value(kept.available());
            out.name("written").value(CodecGoldens.HEX.formatHex(written.toByteArray()));
        } catch (IOException | RuntimeException refused) {
            out.name("result").value("refused");
        }
        DataInputStream skipped = new DataInputStream(new ByteArrayInputStream(bytes));
        try {
            NbtIo.parse(skipped, SkipAll.INSTANCE, NbtAccounter.unlimitedHeap());
            out.name("skipped").value("accepted");
            out.name("skipped_rest").value(skipped.available());
        } catch (IOException | RuntimeException refused) {
            out.name("skipped").value("refused");
        }
    }

    private static Tag networkTag(final String hex) {
        Tag tag = FriendlyByteBuf.readNbt(
            Unpooled.wrappedBuffer(CodecGoldens.HEX.parseHex(hex)), NbtAccounter.unlimitedHeap()
        );
        if (tag == null) {
            throw new IllegalStateException("no tag in " + hex);
        }
        return tag;
    }

    private static void numbers(final JsonObject row, final JsonWriter out) throws IOException {
        if (!(networkTag(row.get("input").getAsString()) instanceof NumericTag number)) {
            throw new IllegalStateException("not a number: " + row);
        }
        out.name("byte").value(number.byteValue());
        out.name("short").value(number.shortValue());
        out.name("int").value(number.intValue());
        out.name("long").value(number.longValue());
        out.name("float_bits").value(String.format("%08x", Float.floatToRawIntBits(number.floatValue())));
        out.name("double_bits").value(String.format("%016x", Double.doubleToRawLongBits(number.doubleValue())));
        out.name("codec_byte").value(decoded(Codec.BYTE, number));
        out.name("codec_short").value(decoded(Codec.SHORT, number));
        out.name("codec_int").value(decoded(Codec.INT, number));
        out.name("codec_long").value(decoded(Codec.LONG, number));
        out.name("codec_float_bits").value(String.format("%08x", Float.floatToRawIntBits(decoded(Codec.FLOAT, number))));
        out.name("codec_double_bits").value(
            String.format("%016x", Double.doubleToRawLongBits(decoded(Codec.DOUBLE, number)))
        );
        out.name("codec_flag").value(decoded(Codec.BOOL, number));
    }

    private static void sequences(final JsonObject row, final JsonWriter out) throws IOException {
        Tag tag = networkTag(row.get("input").getAsString());
        sequence(out, "byte_list", Codec.BYTE.listOf(), tag);
        sequence(out, "int_list", Codec.INT.listOf(), tag);
        sequence(out, "long_list", Codec.LONG.listOf(), tag);
        sequence(out, "byte_array", Codec.BYTE_BUFFER, tag);
        sequence(out, "int_array", Codec.INT_STREAM, tag);
        sequence(out, "long_array", Codec.LONG_STREAM, tag);
    }

    private static <T> void sequence(
        final JsonWriter out, final String name, final Codec<T> codec, final Tag tag
    ) throws IOException {
        out.name(name).value(
            codec.parse(NbtOps.INSTANCE, tag).result()
                .map(value -> {
                    ByteBuf written = Unpooled.buffer();
                    FriendlyByteBuf.writeNbt(written, codec.encodeStart(NbtOps.INSTANCE, value).getOrThrow());
                    return ByteBufUtil.hexDump(written);
                })
                .orElse("refused")
        );
    }

    private static <T> T decoded(final Codec<T> codec, final Tag tag) {
        return codec.parse(NbtOps.INSTANCE, tag).getOrThrow();
    }

    private static void comparison(final JsonObject row, final JsonWriter out) throws IOException {
        Tag left = networkTag(row.get("left").getAsString());
        Tag right = networkTag(row.get("right").getAsString());
        out.name("equal").value(left.equals(right));
        out.name("left_matches_right").value(NbtUtils.compareNbt(right, left, true));
    }

    private static void removal(final JsonObject row, final JsonWriter out) throws Exception {
        Tag tag = PARSER.parseFully(row.get("tag").getAsString());
        try {
            int removed = NbtPathArgument.NbtPath.of(row.get("path").getAsString()).remove(tag);
            out.name("removed").value(removed);
        } catch (RuntimeException refused) {
            out.name("removed").value("error");
        }
        out.name("after").value(tag.toString());
    }

    private static void set(final JsonObject row, final JsonWriter out) throws Exception {
        Tag tag = PARSER.parseFully(row.get("tag").getAsString());
        Tag value = PARSER.parseFully(row.get("value").getAsString());
        try {
            int changed = NbtPathArgument.NbtPath.of(row.get("path").getAsString()).set(tag, value);
            out.name("set").value(changed);
        } catch (CommandSyntaxException | RuntimeException refused) {
            out.name("set").value("error");
        }
        out.name("after").value(tag.toString());
    }

    private static void longString(final JsonObject row, final JsonWriter out) throws IOException {
        String value = row.get("text").getAsString().repeat(row.get("repeat").getAsInt());
        CompoundTag tag = new CompoundTag();
        tag.putString("a", value);
        ByteBuf written = Unpooled.buffer();
        try {
            FriendlyByteBuf.writeNbt(written, tag);
            out.name("network").value(written.readableBytes());
        } catch (RuntimeException refused) {
            out.name("network").value("refused");
        }
        ByteArrayOutputStream file = new ByteArrayOutputStream();
        NbtIo.write(tag, new DataOutputStream(file));
        out.name("file").value(file.size());
    }

    private static void wireString(final JsonObject row, final JsonWriter out) throws IOException {
        ByteBuf buffer = Unpooled.wrappedBuffer(input(row));
        try {
            String value = ByteBufCodecs.stringUtf8(row.get("max").getAsInt()).decode(buffer);
            out.name("result").value("accepted");
            out.name("units_read").value(units(value));
        } catch (DecoderException refused) {
            out.name("result").value("refused");
        }
    }

    private static void wireStringWrite(final JsonObject row, final JsonWriter out) throws IOException {
        String hex = row.get("units").getAsString();
        StringBuilder value = new StringBuilder();
        for (int at = 0; at < hex.length(); at += 4) {
            value.append((char) Integer.parseInt(hex.substring(at, at + 4), 16));
        }
        ByteBuf written = Unpooled.buffer();
        ByteBufCodecs.stringUtf8(32767).encode(written, value.toString());
        out.name("written").value(ByteBufUtil.hexDump(written));
    }

    @FunctionalInterface
    private interface Read<T> {
        T read(ByteBuf input);
    }

    @FunctionalInterface
    private interface Widen<T> {
        long widen(T value);
    }

    private static <T> void integer(
        final JsonObject row, final JsonWriter out, final Read<T> read, final Widen<T> widen
    ) throws IOException {
        ByteBuf buffer = Unpooled.wrappedBuffer(input(row));
        try {
            T value = read.read(buffer);
            out.name("result").value("accepted");
            out.name("value").value(widen.widen(value));
            out.name("rest").value(buffer.readableBytes());
        } catch (RuntimeException refused) {
            out.name("result").value("refused");
        }
    }

    private static String units(final String value) {
        StringBuilder units = new StringBuilder();
        value.chars().forEach(unit -> units.append(String.format("%04x", unit)));
        return units.toString();
    }
}
