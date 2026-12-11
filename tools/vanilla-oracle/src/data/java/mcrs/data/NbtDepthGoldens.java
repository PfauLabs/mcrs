package mcrs.data;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.NbtAccounter;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.visitors.SkipAll;
import net.minecraft.network.FriendlyByteBuf;

final class NbtDepthGoldens {
    private static final int END = 0;
    private static final int BYTE = 1;
    private static final int SHORT = 2;
    private static final int INT = 3;
    private static final int LONG = 4;
    private static final int FLOAT = 5;
    private static final int DOUBLE = 6;
    private static final int BYTE_ARRAY = 7;
    private static final int LIST = 9;
    private static final int COMPOUND = 10;

    private NbtDepthGoldens() {}

    static void depth(final Path current, final Path output) throws Exception {
        JsonObject in = JsonParser.parseString(Files.readString(current, StandardCharsets.UTF_8)).getAsJsonObject();

        CodecGoldens.writeJson(output, "  ", true, out -> {
            out.beginObject();
            out.name("cases").beginArray();
            for (JsonElement element : in.getAsJsonArray("cases")) {
                JsonObject testCase = element.getAsJsonObject();
                int compounds = testCase.get("compounds").getAsInt();
                String inner = testCase.get("inner").getAsString();
                byte[] payload = chain(compounds, inner);
                out.beginObject();
                out.name("compounds").value(compounds);
                out.name("inner").value(inner);
                out.name("deepest_level").value(deepestLevel(compounds, inner));
                out.name("network").value(network(payload));
                out.name("saved").value(saved(payload));
                out.name("saved_skipped").value(savedSkipped(payload));
                out.endObject();
            }
            out.endArray();
            out.endObject();
        });
    }

    private static int deepestLevel(final int compounds, final String inner) {
        return switch (inner) {
            case "none", "byte_array" -> compounds;
            case "compound_list" -> compounds + 2;
            default -> compounds + 1;
        };
    }

    private static byte[] chain(final int compounds, final String inner) throws IOException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        DataOutputStream out = new DataOutputStream(bytes);
        for (int level = 1; level < compounds; level++) {
            out.writeByte(COMPOUND);
            out.writeUTF("a");
        }
        innerEntry(out, inner);
        for (int level = 1; level <= compounds; level++) {
            out.writeByte(END);
        }
        return bytes.toByteArray();
    }

    private static void innerEntry(final DataOutputStream out, final String inner) throws IOException {
        switch (inner) {
            case "none" -> {}
            case "byte_array" -> {
                out.writeByte(BYTE_ARRAY);
                out.writeUTF("a");
                out.writeInt(1);
                out.writeByte(1);
            }
            case "byte_list" -> primitiveList(out, BYTE, 1);
            case "short_list" -> primitiveList(out, SHORT, 2);
            case "int_list" -> primitiveList(out, INT, 4);
            case "long_list" -> primitiveList(out, LONG, 8);
            case "float_list" -> primitiveList(out, FLOAT, 4);
            case "double_list" -> primitiveList(out, DOUBLE, 8);
            case "empty_list" -> listHead(out, END, 0);
            case "empty_compound_list" -> listHead(out, COMPOUND, 0);
            case "compound_list" -> {
                listHead(out, COMPOUND, 1);
                out.writeByte(END);
            }
            default -> throw new IllegalArgumentException("unknown inner kind " + inner);
        }
    }

    private static void primitiveList(final DataOutputStream out, final int kind, final int width) throws IOException {
        listHead(out, kind, 1);
        out.write(new byte[width]);
    }

    private static void listHead(final DataOutputStream out, final int kind, final int count) throws IOException {
        out.writeByte(LIST);
        out.writeUTF("a");
        out.writeByte(kind);
        out.writeInt(count);
    }

    private static String network(final byte[] payload) {
        ByteBuf buffer = Unpooled.buffer();
        buffer.writeByte(COMPOUND);
        buffer.writeBytes(payload);
        try {
            CompoundTag tag = FriendlyByteBuf.readNbt(buffer);
            if (tag == null || buffer.readableBytes() != 0) {
                throw new IllegalStateException("the network read did not take the whole input");
            }
            return "accepted";
        } catch (RuntimeException failure) {
            return refusal(failure);
        }
    }

    private static String saved(final byte[] payload) throws IOException {
        DataInputStream input = savedInput(payload);
        try {
            NbtIo.read(input);
            if (input.available() != 0) {
                throw new IllegalStateException("the saved read did not take the whole input");
            }
            return "accepted";
        } catch (RuntimeException failure) {
            return refusal(failure);
        }
    }

    private static String savedSkipped(final byte[] payload) throws IOException {
        DataInputStream input = savedInput(payload);
        try {
            NbtIo.parse(input, SkipAll.INSTANCE, NbtAccounter.unlimitedHeap());
            if (input.available() != 0) {
                throw new IllegalStateException("the skipping read did not take the whole input");
            }
            return "accepted";
        } catch (RuntimeException failure) {
            return refusal(failure);
        }
    }

    private static DataInputStream savedInput(final byte[] payload) throws IOException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        DataOutputStream out = new DataOutputStream(bytes);
        out.writeByte(COMPOUND);
        out.writeUTF("");
        out.write(payload);
        return new DataInputStream(new ByteArrayInputStream(bytes.toByteArray()));
    }

    private static String refusal(final RuntimeException failure) {
        if (failure instanceof IllegalStateException) {
            throw failure;
        }
        for (Throwable cause = failure; cause != null; cause = cause.getCause()) {
            String message = cause.getMessage();
            if (message != null && message.contains("depth > 512")) {
                return "refused";
            }
        }
        throw new IllegalStateException("a refusal that is not the depth limit", failure);
    }
}
